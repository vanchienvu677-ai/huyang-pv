//! 1:1 高惠 PV (GHPV V2.1 + GHPV View) 纯矢量 SVG 图标引擎
//!
//! 全部图标资产均以独立高精度 `.svg` 文件存放在 `crates/pv-ui-kit/assets/icons/`，
//! 编译期内嵌并通过 `resvg` 光栅化与 `egui::Context` Retina 纹理缓存无损渲染，
//! 彻底告别字形依赖与重复借用粗简笔画的问题。
//!
//! 四大视觉分区色彩与几何规范：
//! 1. **品牌与树控件 / QAT 快速访问栏**：工业石板灰细线系（`#4A5A6E`）+ 淡冰蓝辅助面（`#D8ECFC`）
//! 2. **Ribbon 主/附属构件**：高惠标志性 3D 青蓝渐变金属立体着色（`#8CEBF7 -> #14A2BA -> #0B6175`）
//! 3. **视口快捷工具条**：统一钢蓝线框 + 冰蓝渐变风格（`#2D6EB8` / `#5B97D8` / `#EFF6FE`）
//! 4. **输出与业务交付**：CAD 蓝图工程感与克制语义色（翠绿 BOM、琥珀报价、绿标车间看板）

use egui::{Color32, Context, Id, Painter, Rect, TextureHandle, TextureOptions, pos2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// 全软件矢量 SVG 图标枚举（覆盖品牌、元件树、QAT、9 大 Ribbon、视口工具条与输出交付）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CadIcon {
    // 一、品牌与界面树控件
    AppLogo,
    PanelLeft,
    PanelRight,
    AddAssembly,
    TreeDoc,
    TreeAssembly,
    TreeExpandAll,
    TreeCollapseAll,

    // 二、文件与通用 (QAT 快速访问栏)
    NewDoc,
    OpenDoc,
    SaveDoc,
    SaveAs,
    Undo,
    Redo,
    OrientationFlip,
    InsertPart,
    Delete,
    Refresh,
    Checkpoint,
    CommandSearch,
    Settings,

    // 三、开始与通用计算
    Wizard,
    TechTable,
    StrengthCalc,
    CalcTool,

    // 四、主构件 (GHPV 青蓝 3D 立体渐变系)
    Cylinder,
    EllipticalHead,
    SphereHead,
    Cone,
    ExpansionJoint,
    EquipmentFlange,
    Gasket,
    Tubesheet,
    Skirt,
    Lining,

    // 五、附属件 (GHPV 青蓝 3D 立体渐变系)
    Nozzle,
    Manhole,
    BatchNozzle,
    Saddle,
    SupportLug,
    SupportLeg,
    StiffeningRing,
    LiftingLug,
    SightGlass,
    TowerInternal,

    // 六、换热器
    TubeLayout2d,
    TubeBundle,
    TubeStress20k,
    UTubeHx,
    FloatingHeadHx,
    WoundHx,

    // 七、梯子平台
    LadderPlatform,
    TowerPlatform,
    HorizPlatform,
    StraightLadder,
    BatchPlatforms,

    // 八、料仓 / 储罐 / 球罐
    Silo,
    StorageTank,
    TankBottom,
    TankRoof,
    SpherePetal,
    SphereColumn,
    PreWeld,
    PreWeldBatch,
    PetalSize,

    // 九、视口快捷工具条与交互控件
    ZoomFit,
    ViewCube,
    ViewFront,
    ViewBack,
    ViewLeft,
    ViewRight,
    ViewTop,
    ViewBottom,
    ViewIso,
    Shaded,
    Wireframe,
    HiddenLine,
    Xray,
    EyeAll,
    EyeHide,
    Clip,
    Explode,
    Measure,
    OriginAxis,
    NozzleText,
    CenterMass,
    AutoColor,
    OverallDims,
    ReviewNotes,
    HomeView,
    FormatBrush,

    // 十、输出与业务交付
    ExportStep,
    DxfPreview,
    ExportDxf,
    FeaMesh,
    DeliveryBundle,
    BomExcel,
    QuotePrice,
    CappCard,
    WorkshopMode,
    ServerSync,
    ClashCheck,
}

impl CadIcon {
    /// 全部 102 枚图标枚举数组，供图集页导出与自动化测试遍历校验
    pub const ALL: &'static [Self] = &[
        Self::AppLogo,
        Self::PanelLeft,
        Self::PanelRight,
        Self::AddAssembly,
        Self::TreeDoc,
        Self::TreeAssembly,
        Self::TreeExpandAll,
        Self::TreeCollapseAll,
        Self::NewDoc,
        Self::OpenDoc,
        Self::SaveDoc,
        Self::SaveAs,
        Self::Undo,
        Self::Redo,
        Self::OrientationFlip,
        Self::InsertPart,
        Self::Delete,
        Self::Refresh,
        Self::Checkpoint,
        Self::CommandSearch,
        Self::Settings,
        Self::Wizard,
        Self::TechTable,
        Self::StrengthCalc,
        Self::CalcTool,
        Self::Cylinder,
        Self::EllipticalHead,
        Self::SphereHead,
        Self::Cone,
        Self::ExpansionJoint,
        Self::EquipmentFlange,
        Self::Gasket,
        Self::Tubesheet,
        Self::Skirt,
        Self::Lining,
        Self::Nozzle,
        Self::Manhole,
        Self::BatchNozzle,
        Self::Saddle,
        Self::SupportLug,
        Self::SupportLeg,
        Self::StiffeningRing,
        Self::LiftingLug,
        Self::SightGlass,
        Self::TowerInternal,
        Self::TubeLayout2d,
        Self::TubeBundle,
        Self::TubeStress20k,
        Self::UTubeHx,
        Self::FloatingHeadHx,
        Self::WoundHx,
        Self::LadderPlatform,
        Self::TowerPlatform,
        Self::HorizPlatform,
        Self::StraightLadder,
        Self::BatchPlatforms,
        Self::Silo,
        Self::StorageTank,
        Self::TankBottom,
        Self::TankRoof,
        Self::SpherePetal,
        Self::SphereColumn,
        Self::PreWeld,
        Self::PreWeldBatch,
        Self::PetalSize,
        Self::ZoomFit,
        Self::ViewCube,
        Self::ViewFront,
        Self::ViewBack,
        Self::ViewLeft,
        Self::ViewRight,
        Self::ViewTop,
        Self::ViewBottom,
        Self::ViewIso,
        Self::Shaded,
        Self::Wireframe,
        Self::HiddenLine,
        Self::Xray,
        Self::EyeAll,
        Self::EyeHide,
        Self::Clip,
        Self::Explode,
        Self::Measure,
        Self::OriginAxis,
        Self::NozzleText,
        Self::CenterMass,
        Self::AutoColor,
        Self::OverallDims,
        Self::ReviewNotes,
        Self::HomeView,
        Self::FormatBrush,
        Self::ExportStep,
        Self::DxfPreview,
        Self::ExportDxf,
        Self::FeaMesh,
        Self::DeliveryBundle,
        Self::BomExcel,
        Self::QuotePrice,
        Self::CappCard,
        Self::WorkshopMode,
        Self::ServerSync,
        Self::ClashCheck,
    ];

    /// 图标对应文件名（不含扩展名）
    #[must_use]
    pub const fn id_name(self) -> &'static str {
        match self {
            Self::AppLogo => "app_logo",
            Self::PanelLeft => "panel_left",
            Self::PanelRight => "panel_right",
            Self::AddAssembly => "add_assembly",
            Self::TreeDoc => "tree_doc",
            Self::TreeAssembly => "tree_assembly",
            Self::TreeExpandAll => "tree_expand_all",
            Self::TreeCollapseAll => "tree_collapse_all",
            Self::NewDoc => "new_doc",
            Self::OpenDoc => "open_doc",
            Self::SaveDoc => "save_doc",
            Self::SaveAs => "save_as",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::OrientationFlip => "orientation_flip",
            Self::InsertPart => "insert_part",
            Self::Delete => "delete",
            Self::Refresh => "refresh",
            Self::Checkpoint => "checkpoint",
            Self::CommandSearch => "command_search",
            Self::Settings => "settings",
            Self::Wizard => "wizard",
            Self::TechTable => "tech_table",
            Self::StrengthCalc => "strength_calc",
            Self::CalcTool => "calc_tool",
            Self::Cylinder => "cylinder",
            Self::EllipticalHead => "elliptical_head",
            Self::SphereHead => "sphere_head",
            Self::Cone => "cone",
            Self::ExpansionJoint => "expansion_joint",
            Self::EquipmentFlange => "equipment_flange",
            Self::Gasket => "gasket",
            Self::Tubesheet => "tubesheet",
            Self::Skirt => "skirt",
            Self::Lining => "lining",
            Self::Nozzle => "nozzle",
            Self::Manhole => "manhole",
            Self::BatchNozzle => "batch_nozzle",
            Self::Saddle => "saddle",
            Self::SupportLug => "support_lug",
            Self::SupportLeg => "support_leg",
            Self::StiffeningRing => "stiffening_ring",
            Self::LiftingLug => "lifting_lug",
            Self::SightGlass => "sight_glass",
            Self::TowerInternal => "tower_internal",
            Self::TubeLayout2d => "tube_layout_2d",
            Self::TubeBundle => "tube_bundle",
            Self::TubeStress20k => "tube_stress_20k",
            Self::UTubeHx => "u_tube_hx",
            Self::FloatingHeadHx => "floating_head_hx",
            Self::WoundHx => "wound_hx",
            Self::LadderPlatform => "ladder_platform",
            Self::TowerPlatform => "tower_platform",
            Self::HorizPlatform => "horiz_platform",
            Self::StraightLadder => "straight_ladder",
            Self::BatchPlatforms => "batch_platforms",
            Self::Silo => "silo",
            Self::StorageTank => "storage_tank",
            Self::TankBottom => "tank_bottom",
            Self::TankRoof => "tank_roof",
            Self::SpherePetal => "sphere_petal",
            Self::SphereColumn => "sphere_column",
            Self::PreWeld => "pre_weld",
            Self::PreWeldBatch => "pre_weld_batch",
            Self::PetalSize => "petal_size",
            Self::ZoomFit => "zoom_fit",
            Self::ViewCube => "view_cube",
            Self::ViewFront => "view_front",
            Self::ViewBack => "view_back",
            Self::ViewLeft => "view_left",
            Self::ViewRight => "view_right",
            Self::ViewTop => "view_top",
            Self::ViewBottom => "view_bottom",
            Self::ViewIso => "view_iso",
            Self::Shaded => "shaded",
            Self::Wireframe => "wireframe",
            Self::HiddenLine => "hidden_line",
            Self::Xray => "xray",
            Self::EyeAll => "eye_all",
            Self::EyeHide => "eye_hide",
            Self::Clip => "clip",
            Self::Explode => "explode",
            Self::Measure => "measure",
            Self::OriginAxis => "origin_axis",
            Self::NozzleText => "nozzle_text",
            Self::CenterMass => "center_mass",
            Self::AutoColor => "auto_color",
            Self::OverallDims => "overall_dims",
            Self::ReviewNotes => "review_notes",
            Self::HomeView => "home_view",
            Self::FormatBrush => "format_brush",
            Self::ExportStep => "export_step",
            Self::DxfPreview => "dxf_preview",
            Self::ExportDxf => "export_dxf",
            Self::FeaMesh => "fea_mesh",
            Self::DeliveryBundle => "delivery_bundle",
            Self::BomExcel => "bom_excel",
            Self::QuotePrice => "quote_price",
            Self::CappCard => "capp_card",
            Self::WorkshopMode => "workshop_mode",
            Self::ServerSync => "server_sync",
            Self::ClashCheck => "clash_check",
        }
    }

    /// 图标中文显示名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AppLogo => "品牌徽标",
            Self::PanelLeft => "左侧元件树开关",
            Self::PanelRight => "右侧属性栏开关",
            Self::AddAssembly => "加装配点",
            Self::TreeDoc => "文档根节点",
            Self::TreeAssembly => "装配点基准",
            Self::TreeExpandAll => "展开全部",
            Self::TreeCollapseAll => "收起全部",
            Self::NewDoc => "新建文档",
            Self::OpenDoc => "打开项目",
            Self::SaveDoc => "保存文档",
            Self::SaveAs => "另存/导出",
            Self::Undo => "撤销",
            Self::Redo => "重做",
            Self::OrientationFlip => "立卧转换",
            Self::InsertPart => "插入主构件",
            Self::Delete => "删除",
            Self::Refresh => "刷新适配",
            Self::Checkpoint => "方案快照",
            Self::CommandSearch => "命令搜索",
            Self::Settings => "设置",
            Self::Wizard => "向导建模",
            Self::TechTable => "技术特性表",
            Self::StrengthCalc => "强度计算书",
            Self::CalcTool => "计算工具",
            Self::Cylinder => "筒体",
            Self::EllipticalHead => "椭圆封头",
            Self::SphereHead => "球/碟封头",
            Self::Cone => "锥壳",
            Self::ExpansionJoint => "膨胀节",
            Self::EquipmentFlange => "设备法兰",
            Self::Gasket => "垫片",
            Self::Tubesheet => "固定管板",
            Self::Skirt => "裙座",
            Self::Lining => "特种内衬",
            Self::Nozzle => "工艺管口",
            Self::Manhole => "法兰人孔",
            Self::BatchNozzle => "批量管口",
            Self::Saddle => "卧式鞍座",
            Self::SupportLug => "立式耳座",
            Self::SupportLeg => "A/C支腿",
            Self::StiffeningRing => "外加强圈",
            Self::LiftingLug => "吊耳/轴耳",
            Self::SightGlass => "视镜",
            Self::TowerInternal => "塔盘/填料",
            Self::TubeLayout2d => "2D交互布管",
            Self::TubeBundle => "管束模板",
            Self::TubeStress20k => "万管渲染自检",
            Self::UTubeHx => "U形管向导",
            Self::FloatingHeadHx => "浮头/填料函",
            Self::WoundHx => "绕管换热器",
            Self::LadderPlatform => "螺旋盘梯",
            Self::TowerPlatform => "塔器平台",
            Self::HorizPlatform => "卧式平台",
            Self::StraightLadder => "带笼直梯",
            Self::BatchPlatforms => "批量20层平台",
            Self::Silo => "工业料仓",
            Self::StorageTank => "常压储罐",
            Self::TankBottom => "罐底板排版",
            Self::TankRoof => "自支撑拱顶",
            Self::SpherePetal => "球壳板",
            Self::SphereColumn => "赤道支柱",
            Self::PreWeld => "预焊件",
            Self::PreWeldBatch => "批量预焊件",
            Self::PetalSize => "瓜瓣尺寸",
            Self::ZoomFit => "缩放适配",
            Self::ViewCube => "三维视角盒",
            Self::ViewFront => "前视图",
            Self::ViewBack => "后视图",
            Self::ViewLeft => "左视图",
            Self::ViewRight => "右视图",
            Self::ViewTop => "顶视图",
            Self::ViewBottom => "底视图",
            Self::ViewIso => "等轴测",
            Self::Shaded => "实体边线",
            Self::Wireframe => "线框模式",
            Self::HiddenLine => "投影消隐",
            Self::Xray => "壳体半透明",
            Self::EyeAll => "全部显示",
            Self::EyeHide => "隐藏构件",
            Self::Clip => "三向剖切",
            Self::Explode => "抽芯爆炸",
            Self::Measure => "表面测距",
            Self::OriginAxis => "空间基准轴",
            Self::NozzleText => "管口位号",
            Self::CenterMass => "整机重心",
            Self::AutoColor => "自动配色",
            Self::OverallDims => "外形尺寸",
            Self::ReviewNotes => "3D批注气泡",
            Self::HomeView => "主页视角",
            Self::FormatBrush => "外观格式刷",
            Self::ExportStep => "STEP导出",
            Self::DxfPreview => "2D图预览",
            Self::ExportDxf => "2D施工图",
            Self::FeaMesh => "有限元FEA",
            Self::DeliveryBundle => "工程交付包",
            Self::BomExcel => "材料BOM",
            Self::QuotePrice => "14列报价",
            Self::CappCard => "工艺过程卡",
            Self::WorkshopMode => "车间报工看板",
            Self::ServerSync => "PDMS/E3D接口",
            Self::ClashCheck => "干涉净距",
        }
    }

    /// 图标分类分组名称
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::AppLogo
            | Self::PanelLeft
            | Self::PanelRight
            | Self::AddAssembly
            | Self::TreeDoc
            | Self::TreeAssembly
            | Self::TreeExpandAll
            | Self::TreeCollapseAll => "品牌与元件树控件",
            Self::NewDoc
            | Self::OpenDoc
            | Self::SaveDoc
            | Self::SaveAs
            | Self::Undo
            | Self::Redo
            | Self::OrientationFlip
            | Self::InsertPart
            | Self::Delete
            | Self::Refresh
            | Self::Checkpoint
            | Self::CommandSearch
            | Self::Settings => "快速访问栏 (QAT)",
            Self::Wizard | Self::TechTable | Self::StrengthCalc | Self::CalcTool => {
                "开始与规范计算"
            }
            Self::Cylinder
            | Self::EllipticalHead
            | Self::SphereHead
            | Self::Cone
            | Self::ExpansionJoint
            | Self::EquipmentFlange
            | Self::Gasket
            | Self::Tubesheet
            | Self::Skirt
            | Self::Lining => "主构件 (3D 青蓝立体)",
            Self::Nozzle
            | Self::Manhole
            | Self::BatchNozzle
            | Self::Saddle
            | Self::SupportLug
            | Self::SupportLeg
            | Self::StiffeningRing
            | Self::LiftingLug
            | Self::SightGlass
            | Self::TowerInternal => "附属件 (3D 青蓝立体)",
            Self::TubeLayout2d
            | Self::TubeBundle
            | Self::TubeStress20k
            | Self::UTubeHx
            | Self::FloatingHeadHx
            | Self::WoundHx => "管壳与绕管换热器",
            Self::LadderPlatform
            | Self::TowerPlatform
            | Self::HorizPlatform
            | Self::StraightLadder
            | Self::BatchPlatforms => "梯子与操作平台",
            Self::Silo
            | Self::StorageTank
            | Self::TankBottom
            | Self::TankRoof
            | Self::SpherePetal
            | Self::SphereColumn
            | Self::PreWeld
            | Self::PreWeldBatch
            | Self::PetalSize => "料仓 / 储罐 / 球罐",
            Self::ZoomFit
            | Self::ViewCube
            | Self::ViewFront
            | Self::ViewBack
            | Self::ViewLeft
            | Self::ViewRight
            | Self::ViewTop
            | Self::ViewBottom
            | Self::ViewIso
            | Self::Shaded
            | Self::Wireframe
            | Self::HiddenLine
            | Self::Xray
            | Self::EyeAll
            | Self::EyeHide
            | Self::Clip
            | Self::Explode
            | Self::Measure
            | Self::OriginAxis
            | Self::NozzleText
            | Self::CenterMass
            | Self::AutoColor
            | Self::OverallDims
            | Self::ReviewNotes
            | Self::HomeView
            | Self::FormatBrush => "视口快捷工具条",
            Self::ExportStep
            | Self::DxfPreview
            | Self::ExportDxf
            | Self::FeaMesh
            | Self::DeliveryBundle
            | Self::BomExcel
            | Self::QuotePrice
            | Self::CappCard
            | Self::WorkshopMode
            | Self::ServerSync
            | Self::ClashCheck => "输出与工程业务交付",
        }
    }

    /// 获取编译期内嵌的 SVG 原始字节流
    #[must_use]
    pub const fn svg_bytes(self) -> &'static [u8] {
        match self {
            Self::AppLogo => include_bytes!("../assets/icons/app_logo.svg"),
            Self::PanelLeft => include_bytes!("../assets/icons/panel_left.svg"),
            Self::PanelRight => include_bytes!("../assets/icons/panel_right.svg"),
            Self::AddAssembly => include_bytes!("../assets/icons/add_assembly.svg"),
            Self::TreeDoc => include_bytes!("../assets/icons/tree_doc.svg"),
            Self::TreeAssembly => include_bytes!("../assets/icons/tree_assembly.svg"),
            Self::TreeExpandAll => include_bytes!("../assets/icons/tree_expand_all.svg"),
            Self::TreeCollapseAll => include_bytes!("../assets/icons/tree_collapse_all.svg"),
            Self::NewDoc => include_bytes!("../assets/icons/new_doc.svg"),
            Self::OpenDoc => include_bytes!("../assets/icons/open_doc.svg"),
            Self::SaveDoc => include_bytes!("../assets/icons/save_doc.svg"),
            Self::SaveAs => include_bytes!("../assets/icons/save_as.svg"),
            Self::Undo => include_bytes!("../assets/icons/undo.svg"),
            Self::Redo => include_bytes!("../assets/icons/redo.svg"),
            Self::OrientationFlip => include_bytes!("../assets/icons/orientation_flip.svg"),
            Self::InsertPart => include_bytes!("../assets/icons/insert_part.svg"),
            Self::Delete => include_bytes!("../assets/icons/delete.svg"),
            Self::Refresh => include_bytes!("../assets/icons/refresh.svg"),
            Self::Checkpoint => include_bytes!("../assets/icons/checkpoint.svg"),
            Self::CommandSearch => include_bytes!("../assets/icons/command_search.svg"),
            Self::Settings => include_bytes!("../assets/icons/settings.svg"),
            Self::Wizard => include_bytes!("../assets/icons/wizard.svg"),
            Self::TechTable => include_bytes!("../assets/icons/tech_table.svg"),
            Self::StrengthCalc => include_bytes!("../assets/icons/strength_calc.svg"),
            Self::CalcTool => include_bytes!("../assets/icons/calc_tool.svg"),
            Self::Cylinder => include_bytes!("../assets/icons/cylinder.svg"),
            Self::EllipticalHead => include_bytes!("../assets/icons/elliptical_head.svg"),
            Self::SphereHead => include_bytes!("../assets/icons/sphere_head.svg"),
            Self::Cone => include_bytes!("../assets/icons/cone.svg"),
            Self::ExpansionJoint => include_bytes!("../assets/icons/expansion_joint.svg"),
            Self::EquipmentFlange => include_bytes!("../assets/icons/equipment_flange.svg"),
            Self::Gasket => include_bytes!("../assets/icons/gasket.svg"),
            Self::Tubesheet => include_bytes!("../assets/icons/tubesheet.svg"),
            Self::Skirt => include_bytes!("../assets/icons/skirt.svg"),
            Self::Lining => include_bytes!("../assets/icons/lining.svg"),
            Self::Nozzle => include_bytes!("../assets/icons/nozzle.svg"),
            Self::Manhole => include_bytes!("../assets/icons/manhole.svg"),
            Self::BatchNozzle => include_bytes!("../assets/icons/batch_nozzle.svg"),
            Self::Saddle => include_bytes!("../assets/icons/saddle.svg"),
            Self::SupportLug => include_bytes!("../assets/icons/support_lug.svg"),
            Self::SupportLeg => include_bytes!("../assets/icons/support_leg.svg"),
            Self::StiffeningRing => include_bytes!("../assets/icons/stiffening_ring.svg"),
            Self::LiftingLug => include_bytes!("../assets/icons/lifting_lug.svg"),
            Self::SightGlass => include_bytes!("../assets/icons/sight_glass.svg"),
            Self::TowerInternal => include_bytes!("../assets/icons/tower_internal.svg"),
            Self::TubeLayout2d => include_bytes!("../assets/icons/tube_layout_2d.svg"),
            Self::TubeBundle => include_bytes!("../assets/icons/tube_bundle.svg"),
            Self::TubeStress20k => include_bytes!("../assets/icons/tube_stress_20k.svg"),
            Self::UTubeHx => include_bytes!("../assets/icons/u_tube_hx.svg"),
            Self::FloatingHeadHx => include_bytes!("../assets/icons/floating_head_hx.svg"),
            Self::WoundHx => include_bytes!("../assets/icons/wound_hx.svg"),
            Self::LadderPlatform => include_bytes!("../assets/icons/ladder_platform.svg"),
            Self::TowerPlatform => include_bytes!("../assets/icons/tower_platform.svg"),
            Self::HorizPlatform => include_bytes!("../assets/icons/horiz_platform.svg"),
            Self::StraightLadder => include_bytes!("../assets/icons/straight_ladder.svg"),
            Self::BatchPlatforms => include_bytes!("../assets/icons/batch_platforms.svg"),
            Self::Silo => include_bytes!("../assets/icons/silo.svg"),
            Self::StorageTank => include_bytes!("../assets/icons/storage_tank.svg"),
            Self::TankBottom => include_bytes!("../assets/icons/tank_bottom.svg"),
            Self::TankRoof => include_bytes!("../assets/icons/tank_roof.svg"),
            Self::SpherePetal => include_bytes!("../assets/icons/sphere_petal.svg"),
            Self::SphereColumn => include_bytes!("../assets/icons/sphere_column.svg"),
            Self::PreWeld => include_bytes!("../assets/icons/pre_weld.svg"),
            Self::PreWeldBatch => include_bytes!("../assets/icons/pre_weld_batch.svg"),
            Self::PetalSize => include_bytes!("../assets/icons/petal_size.svg"),
            Self::ZoomFit => include_bytes!("../assets/icons/zoom_fit.svg"),
            Self::ViewCube => include_bytes!("../assets/icons/view_cube.svg"),
            Self::ViewFront => include_bytes!("../assets/icons/view_front.svg"),
            Self::ViewBack => include_bytes!("../assets/icons/view_back.svg"),
            Self::ViewLeft => include_bytes!("../assets/icons/view_left.svg"),
            Self::ViewRight => include_bytes!("../assets/icons/view_right.svg"),
            Self::ViewTop => include_bytes!("../assets/icons/view_top.svg"),
            Self::ViewBottom => include_bytes!("../assets/icons/view_bottom.svg"),
            Self::ViewIso => include_bytes!("../assets/icons/view_iso.svg"),
            Self::Shaded => include_bytes!("../assets/icons/shaded.svg"),
            Self::Wireframe => include_bytes!("../assets/icons/wireframe.svg"),
            Self::HiddenLine => include_bytes!("../assets/icons/hidden_line.svg"),
            Self::Xray => include_bytes!("../assets/icons/xray.svg"),
            Self::EyeAll => include_bytes!("../assets/icons/eye_all.svg"),
            Self::EyeHide => include_bytes!("../assets/icons/eye_hide.svg"),
            Self::Clip => include_bytes!("../assets/icons/clip.svg"),
            Self::Explode => include_bytes!("../assets/icons/explode.svg"),
            Self::Measure => include_bytes!("../assets/icons/measure.svg"),
            Self::OriginAxis => include_bytes!("../assets/icons/origin_axis.svg"),
            Self::NozzleText => include_bytes!("../assets/icons/nozzle_text.svg"),
            Self::CenterMass => include_bytes!("../assets/icons/center_mass.svg"),
            Self::AutoColor => include_bytes!("../assets/icons/auto_color.svg"),
            Self::OverallDims => include_bytes!("../assets/icons/overall_dims.svg"),
            Self::ReviewNotes => include_bytes!("../assets/icons/review_notes.svg"),
            Self::HomeView => include_bytes!("../assets/icons/home_view.svg"),
            Self::FormatBrush => include_bytes!("../assets/icons/format_brush.svg"),
            Self::ExportStep => include_bytes!("../assets/icons/export_step.svg"),
            Self::DxfPreview => include_bytes!("../assets/icons/dxf_preview.svg"),
            Self::ExportDxf => include_bytes!("../assets/icons/export_dxf.svg"),
            Self::FeaMesh => include_bytes!("../assets/icons/fea_mesh.svg"),
            Self::DeliveryBundle => include_bytes!("../assets/icons/delivery_bundle.svg"),
            Self::BomExcel => include_bytes!("../assets/icons/bom_excel.svg"),
            Self::QuotePrice => include_bytes!("../assets/icons/quote_price.svg"),
            Self::CappCard => include_bytes!("../assets/icons/capp_card.svg"),
            Self::WorkshopMode => include_bytes!("../assets/icons/workshop_mode.svg"),
            Self::ServerSync => include_bytes!("../assets/icons/server_sync.svg"),
            Self::ClashCheck => include_bytes!("../assets/icons/clash_check.svg"),
        }
    }
}

type IconCacheMap = HashMap<(CadIcon, u32, bool), TextureHandle>;

/// 将指定枚举对应的内嵌 SVG 光栅化为预乘 RGBA `egui::ColorImage`
#[must_use]
pub fn rasterize_svg(icon: CadIcon, size_px: u32, dimmed: bool) -> Option<egui::ColorImage> {
    let target = size_px.clamp(16, 256);
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(icon.svg_bytes(), &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(target, target)?;

    let svg_size = tree.size();
    let sx = target as f32 / svg_size.width().max(1.0);
    let sy = target as f32 / svg_size.height().max(1.0);
    let scale = sx.min(sy);
    let tx = (target as f32 - svg_size.width() * scale) * 0.5;
    let ty = (target as f32 - svg_size.height() * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    if dimmed {
        let data = pixmap.data_mut();
        // clippy 1.100 起 chunks_exact_mut(常量) 建议改用 as_chunks_mut::<N>().0
        for px in data.as_chunks_mut::<4>().0 {
            let a = px[3] as f32;
            if a > 0.0 {
                let r = px[0] as f32;
                let g = px[1] as f32;
                let b = px[2] as f32;
                let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                let nr = (r * 0.35 + luma * 0.65) * 0.52;
                let ng = (g * 0.35 + luma * 0.65) * 0.52;
                let nb = (b * 0.35 + luma * 0.65) * 0.52;
                let na = (a * 0.52).round().clamp(0.0, 255.0) as u8;
                px[0] = nr.round().clamp(0.0, na as f32) as u8;
                px[1] = ng.round().clamp(0.0, na as f32) as u8;
                px[2] = nb.round().clamp(0.0, na as f32) as u8;
                px[3] = na;
            }
        }
    }

    Some(egui::ColorImage::from_rgba_premultiplied(
        [target as usize, target as usize],
        pixmap.data(),
    ))
}

/// 获取或创建缓存的 SVG GPU 纹理句柄
fn get_or_load_icon_texture(
    ctx: &Context,
    icon: CadIcon,
    size_px: u32,
    dimmed: bool,
) -> Option<TextureHandle> {
    let cache = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<IconCacheMap>>>(Id::unique("ghpv_svg_icon_cache"))
            .clone()
    });

    let key = (icon, size_px, dimmed);
    if let Ok(guard) = cache.lock()
        && let Some(tex) = guard.get(&key)
    {
        return Some(tex.clone());
    }

    let img = rasterize_svg(icon, size_px, dimmed)?;
    let tex_name = format!("svg:{}:{size_px}:{dimmed}", icon.id_name());
    let tex = ctx.load_texture(tex_name, img, TextureOptions::LINEAR);

    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, tex.clone());
    }
    Some(tex)
}

/// 在给定矩形区域内绘制无损矢量 SVG 图标（自动适配 Retina DPI 并按像素分档缓存）
pub fn paint_icon(painter: &Painter, rect: Rect, icon: CadIcon, dimmed: bool) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point().max(1.0);
    let raw_px = (rect.width().max(rect.height()) * ppp).ceil() as u32;
    let bucket_px = raw_px.div_ceil(8).saturating_mul(8).clamp(24, 128);

    if let Some(tex) = get_or_load_icon_texture(ctx, icon, bucket_px, dimmed) {
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // 极端降级兜底：绘制细灰占位框
        painter.rect_stroke(
            rect.shrink(2.0),
            2.0,
            egui::Stroke::new(1.0, Color32::from_rgb(148, 163, 184)),
            egui::StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_xml_comments(xml: &str) -> String {
        let mut out = String::with_capacity(xml.len());
        let mut rest = xml;
        while let Some(start) = rest.find("<!--") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 4..];
            if let Some(end) = after.find("-->") {
                rest = &after[end + 3..];
            } else {
                rest = "";
                break;
            }
        }
        out.push_str(rest);
        out
    }

    #[test]
    fn all_svg_icons_rasterize_with_visible_pixels() {
        assert_eq!(
            CadIcon::ALL.len(),
            102,
            "图标清单数量应与 102 枚 SVG 资产严格对齐"
        );
        for &icon in CadIcon::ALL {
            let xml = std::str::from_utf8(icon.svg_bytes()).ok();
            assert!(xml.is_some(), "{} 应为合法 UTF-8 SVG", icon.id_name());
            if let Some(s) = xml {
                let stripped = strip_xml_comments(s);
                assert!(
                    !stripped.contains("<text"),
                    "{} 不得包含 <text> 元素以防无系统字体特性下丢失文字",
                    icon.id_name()
                );
            }

            for (px, dim) in [(48, false), (24, false), (48, true)] {
                let img = rasterize_svg(icon, px, dim);
                assert!(
                    img.is_some(),
                    "图标 {} ({}px, dimmed={}) 光栅化失败",
                    icon.id_name(),
                    px,
                    dim
                );
                if let Some(im) = img {
                    let visible = im.pixels.iter().filter(|c| c.a() > 0).count();
                    assert!(
                        visible > 12,
                        "图标 {} ({}px, dimmed={}) 有效像素过少: {visible}",
                        icon.id_name(),
                        px,
                        dim
                    );
                }
            }
        }
    }

    /// 交付包图标称谓与全仓主称谓一致（AGENTS.md 第 14 条 + 票4 杂项）：
    /// 统一为「工程交付包」，禁止「一键交付包」等变体回潮
    #[test]
    fn delivery_bundle_icon_uses_unified_naming() {
        assert_eq!(CadIcon::DeliveryBundle.label(), "工程交付包");
        let banned = concat!("一键交付", "包");
        for &icon in CadIcon::ALL {
            assert!(
                !icon.label().contains(banned),
                "图标「{}」称谓残留交付包变体「{}」",
                icon.id_name(),
                icon.label()
            );
        }
    }
}
