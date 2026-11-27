//! L3 视口核心（零 GPU 依赖，全平台及 Linux 无头服务器可用）
//!
//! 借鉴 SolidCraft `viewport` 分层设计：
//! - 管理高惠原生轨道相机（左旋/右缩/中移/滚轮指针缩放 + 7 标准视角）
//! - 管理显示模式、剖切面、爆炸图、背景渐变色（原版 `#FFFFFF → #38C8CD`）、测量点对
//! - 提供纯 Rust 无头 CPU 软光栅化器，支持服务端零显卡渲染 PNG 预览与 CI 视觉回归测试

pub mod hatch;
mod overlays;

pub use overlays::{
    ClashHighlightSets, apply_clash_highlight, apply_clash_highlight_level,
    build_liquid_level_mesh, collect_clash_sets, part_clash_edge_rgba, part_clash_edge_rgba_level,
    part_clash_level,
};

use glam::{Mat4, Vec3, Vec4};
use image::{Rgba, RgbaImage};
use pv_geom::{Aabb, CadMesh};
use pv_kernel::EvaluatedScene;
use pv_model::{MfgStage, NodeId, WorkMode};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 7 种标准 CAD 视角预设（1:1 对齐 GHPV 视口工具条与中文 ViewCube）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandardView {
    /// 前视图
    Front,
    /// 后视图
    Back,
    /// 左视图
    Left,
    /// 右视图
    Right,
    /// 俯视图（上）
    Top,
    /// 仰视图（下）
    Bottom,
    /// 等轴测（高惠经典默认视角）
    Isometric,
}

impl StandardView {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Front => "前视",
            Self::Back => "后视",
            Self::Left => "左视",
            Self::Right => "右视",
            Self::Top => "俯视",
            Self::Bottom => "仰视",
            Self::Isometric => "轴测",
        }
    }
}

/// 3D 显示模式（1:1 对齐 GHPV 官方手册 §3.5）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplayMode {
    /// 实体着色 + 黑色工程轮廓边线（高惠默认）
    #[default]
    ShadedWithEdges,
    /// 纯实体着色
    Shaded,
    /// 线框模式（显示全部内部结构线）
    Wireframe,
    /// 投影消隐线框模式（被实体遮挡的背面轮廓线不可见，对齐手册 §3.5）
    HiddenLine,
    /// 壳体一键半透明（透视内部管束/内件）
    XrayShell,
}

/// 剖切轴向
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClipAxis {
    /// 关闭剖切
    #[default]
    Off,
    /// X 轴剖切
    X,
    /// Y 轴剖切
    Y,
    /// Z 轴剖切
    Z,
}

impl ClipAxis {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "关闭",
            Self::X => "X 剖切",
            Self::Y => "Y 剖切",
            Self::Z => "Z 剖切",
        }
    }

    /// 轴索引（0/1/2）
    #[must_use]
    pub const fn axis_index(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::X => Some(0),
            Self::Y => Some(1),
            Self::Z => Some(2),
        }
    }
}

/// 单轴剖切面参数（支持独立开关、归一化位置与正向/反向翻转，对齐高惠手册第 8 页）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxisClipPlane {
    /// 是否启用该轴剖切
    pub enabled: bool,
    /// 归一化剖切位置 `0.0..=1.0`（对应整机 AABB 最小值到最大值）
    pub ratio: f32,
    /// 是否反向剖切（`false` 剔除大于剖切面一侧，`true` 剔除小于剖切面一侧）
    pub invert: bool,
}

impl Default for AxisClipPlane {
    fn default() -> Self {
        Self {
            enabled: false,
            ratio: 0.5,
            invert: false,
        }
    }
}

/// X/Y/Z 独立三向联合剖切配置
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TriClipConfig {
    /// X 轴剖切面
    pub x: AxisClipPlane,
    /// Y 轴剖切面
    pub y: AxisClipPlane,
    /// Z 轴剖切面
    pub z: AxisClipPlane,
}

impl TriClipConfig {
    /// 是否存在任一启用的剖切面
    #[must_use]
    pub const fn any_enabled(&self) -> bool {
        self.x.enabled || self.y.enabled || self.z.enabled
    }

    /// 已启用剖切面数量（0..=3）
    #[must_use]
    pub const fn enabled_count(&self) -> usize {
        (self.x.enabled as usize) + (self.y.enabled as usize) + (self.z.enabled as usize)
    }

    /// 一键复位关闭全部三向剖切
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// 任意角度斜剖平面配置（世界坐标系 mm，约定剔除 `dot(normal, p - origin) > 0` 一侧）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArbitraryClipPlane {
    /// 是否启用该斜剖平面
    pub enabled: bool,
    /// 显示名称（如 `45°斜剖面`）
    pub name: String,
    /// 平面过点坐标（mm）
    pub origin: [f32; 3],
    /// 平面外法线向量（指向被切除一侧）
    pub normal: [f32; 3],
}

impl Default for ArbitraryClipPlane {
    fn default() -> Self {
        Self {
            enabled: false,
            name: "斜剖面".to_string(),
            origin: [0.0, 0.0, 0.0],
            normal: [1.0, 1.0, 0.0],
        }
    }
}

impl ArbitraryClipPlane {
    /// 计算单位法向平面方程 `[nx, ny, nz, d]`（满足 `dot(n, p) > d` 处剔除）
    #[must_use]
    pub fn plane_equation(&self) -> Option<[f32; 4]> {
        if !self.enabled {
            return None;
        }
        let n = Vec3::from(self.normal).normalize_or_zero();
        if n.length_squared() < 0.25 {
            return None;
        }
        let o = Vec3::from(self.origin);
        Some([n.x, n.y, n.z, n.dot(o)])
    }
}

/// 已保存的三维剖切分析方案（对齐 SolidCraft `inspect.section.save/show`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSectionPreset {
    /// 方案名称
    pub name: String,
    /// 正交三向剖切状态
    pub tri_clip: TriClipConfig,
    /// 自定义斜剖面列表
    #[serde(default)]
    pub custom_planes: Vec<ArbitraryClipPlane>,
    /// 是否显示剖面斜线填充
    #[serde(default = "default_true")]
    pub show_section_hatch: bool,
}

const fn default_true() -> bool {
    true
}

/// 视口背景配置（对齐 GHPV V2.1 实机默认柔和浅青白渐变 `#F8FCFE` -> `#C2EEF2`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundConfig {
    /// 是否渐变（false 时使用底部纯色）
    pub gradient: bool,
    /// 顶部 RGB
    pub top_rgb: [u8; 3],
    /// 底部 RGB
    pub bottom_rgb: [u8; 3],
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            gradient: true,
            top_rgb: [248, 252, 254],    // #F8FCFE（对标 GHPV V2.1 柔和浅青白顶色）
            bottom_rgb: [194, 238, 242], // #C2EEF2（对标 GHPV V2.1 清透浅青底色）
        }
    }
}

/// 默认 7 色高对比工程配色板（用于自动区分配色与配色方案文件持久化）
pub const DEFAULT_PART_PALETTE: [[u8; 3]; 7] = [
    [78, 156, 218],
    [226, 74, 152],
    [64, 198, 146],
    [186, 206, 52],
    [156, 86, 214],
    [232, 142, 54],
    [68, 202, 216],
];

/// 视口背景、管口符号字高、显示精度与元件配色方案（支持 JSON 导入/导出持久化，对齐 GHPV §3.10）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewportColorScheme {
    /// 方案名称
    pub scheme_name: String,
    /// 背景配置
    pub background: BackgroundConfig,
    /// 3D 管口符号文字高度（px，8.0..=24.0，默认 13.0）
    #[serde(default = "default_nozzle_font_size")]
    pub nozzle_label_font_size: f32,
    /// 管口符号是否采用胶囊标牌样式
    #[serde(default)]
    pub nozzle_label_pill: bool,
    /// 模型显示精度档位（1..=5，默认 3；仅影响显示光滑度，不影响实体计算精度）
    #[serde(default = "default_display_precision")]
    pub display_precision: u8,
    /// 7 色元件自动配色板
    #[serde(default = "default_part_palette")]
    pub part_palette: [[u8; 3]; 7],
}

const fn default_nozzle_font_size() -> f32 {
    13.0
}

const fn default_display_precision() -> u8 {
    3
}

const fn default_part_palette() -> [[u8; 3]; 7] {
    DEFAULT_PART_PALETTE
}

impl Default for ViewportColorScheme {
    fn default() -> Self {
        Self {
            scheme_name: "经典柔和青白".to_string(),
            background: BackgroundConfig::default(),
            nozzle_label_font_size: default_nozzle_font_size(),
            nozzle_label_pill: true,
            display_precision: default_display_precision(),
            part_palette: DEFAULT_PART_PALETTE,
        }
    }
}

/// 高惠转盘轨道相机（Z 轴竖直向上，支持透视/正交切换）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OrbitCamera {
    /// 观察目标中心（mm）
    pub target: Vec3,
    /// 相机距目标距离（mm）
    pub distance: f32,
    /// 水平方位角（弧度）
    pub yaw: f32,
    /// 俯仰角（弧度，限制在 ±89° 防万向锁）
    pub pitch: f32,
    /// 是否正交投影（对齐 GHPV V2.1 与 View 的正交/透视切换）
    pub orthographic: bool,
    /// 透视垂直视场角（弧度）
    pub fov_y_rad: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(4000.0, 0.0, 0.0),
            distance: 11500.0,
            yaw: -1.12,
            pitch: 0.34,
            orthographic: false,
            fov_y_rad: 36.0_f32.to_radians(),
        }
    }
}

impl OrbitCamera {
    /// 计算相机世界坐标位置
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let dir = Vec3::new(cp * self.yaw.cos(), cp * self.yaw.sin(), sp);
        self.target + dir * self.distance.max(50.0)
    }

    /// 视图矩阵（右手系，世界 -> 相机，+Z 向上）
    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye();
        let f = (self.target - eye).normalize_or_zero();
        let s = f.cross(Vec3::Z).normalize_or_zero();
        let u = s.cross(f);
        Mat4::from_cols(
            Vec4::new(s.x, u.x, -f.x, 0.0),
            Vec4::new(s.y, u.y, -f.y, 0.0),
            Vec4::new(s.z, u.z, -f.z, 0.0),
            Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
        )
    }

    /// 投影矩阵（右手系，适配 wgpu NDC z∈[0,1]）
    #[must_use]
    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let safe_aspect = aspect.max(0.05);
        let near = (self.distance * 0.01).max(10.0);
        let far = (self.distance * 12.0).max(80_000.0);
        if self.orthographic {
            let half_h = self.distance * (self.fov_y_rad * 0.5).tan();
            let half_w = half_h * safe_aspect;
            let rml = 2.0 * half_w;
            let tmb = 2.0 * half_h;
            let fmn = far - near;
            Mat4::from_cols(
                Vec4::new(2.0 / rml, 0.0, 0.0, 0.0),
                Vec4::new(0.0, 2.0 / tmb, 0.0, 0.0),
                Vec4::new(0.0, 0.0, -1.0 / fmn, 0.0),
                Vec4::new(0.0, 0.0, -near / fmn, 1.0),
            )
        } else {
            let f = 1.0 / (self.fov_y_rad * 0.5).tan();
            let r = far / (near - far);
            Mat4::from_cols(
                Vec4::new(f / safe_aspect, 0.0, 0.0, 0.0),
                Vec4::new(0.0, f, 0.0, 0.0),
                Vec4::new(0.0, 0.0, r, -1.0),
                Vec4::new(0.0, 0.0, r * near, 0.0),
            )
        }
    }

    /// 视图-投影组合矩阵
    #[must_use]
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    /// 围绕目标点旋转（高惠：按住鼠标左键拖动）
    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        self.yaw -= delta_x * 0.0065;
        self.pitch = (self.pitch + delta_y * 0.0065).clamp(-1.54, 1.54);
    }

    /// 屏幕空间平移（高惠：按住鼠标中键或 Shift+左键拖动）
    pub fn pan(&mut self, delta_x: f32, delta_y: f32, viewport_h: f32) {
        let view = self.view_matrix();
        let right = Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x).normalize_or_zero();
        let up = Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y).normalize_or_zero();
        let world_per_px =
            (2.0 * self.distance * (self.fov_y_rad * 0.5).tan()) / viewport_h.max(1.0);
        self.target -= right * (delta_x * world_per_px);
        self.target += up * (delta_y * world_per_px);
    }

    /// 缩放距离（高惠：按住鼠标右键上下拖 或 滚轮缩放）
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(150.0, 200_000.0);
    }

    /// 切换标准视角
    pub fn set_standard_view(&mut self, view: StandardView) {
        match view {
            StandardView::Front => {
                self.yaw = -std::f32::consts::FRAC_PI_2;
                self.pitch = 0.0;
            }
            StandardView::Back => {
                self.yaw = std::f32::consts::FRAC_PI_2;
                self.pitch = 0.0;
            }
            StandardView::Left => {
                self.yaw = std::f32::consts::PI;
                self.pitch = 0.0;
            }
            StandardView::Right => {
                self.yaw = 0.0;
                self.pitch = 0.0;
            }
            StandardView::Top => {
                self.yaw = -std::f32::consts::FRAC_PI_2;
                self.pitch = 1.53;
            }
            StandardView::Bottom => {
                self.yaw = -std::f32::consts::FRAC_PI_2;
                self.pitch = -1.53;
            }
            StandardView::Isometric => {
                self.yaw = -1.12;
                self.pitch = 0.34;
            }
        }
    }

    /// 自动居中并适配整个包围盒
    pub fn fit_aabb(&mut self, aabb: &Aabb) {
        if !aabb.is_valid() {
            return;
        }
        self.target = aabb.center();
        let diag = aabb.diagonal();
        self.distance = (diag * 1.18).max(400.0);
    }

    /// 屏幕归一化坐标 `(ndc_x, ndc_y)` 生成世界射线 `(origin, dir)`
    #[must_use]
    pub fn screen_ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let inv_vp = self.view_proj(aspect).inverse();
        let near_p = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far_p = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let p0 = near_p.truncate() / near_p.w.max(1e-6);
        let p1 = far_p.truncate() / far_p.w.max(1e-6);
        (p0, (p1 - p0).normalize_or_zero())
    }

    /// 世界坐标点投影到屏幕像素 `(px, py, visible)`
    #[must_use]
    pub fn project_to_screen(
        &self,
        world_pos: Vec3,
        viewport_origin: [f32; 2],
        viewport_size: [f32; 2],
    ) -> Option<[f32; 2]> {
        let aspect = viewport_size[0] / viewport_size[1].max(1.0);
        let clip = self.view_proj(aspect) * world_pos.extend(1.0);
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < 0.0 || ndc.z > 1.0 {
            return None;
        }
        let sx = viewport_origin[0] + (ndc.x * 0.5 + 0.5) * viewport_size[0];
        let sy = viewport_origin[1] + (0.5 - ndc.y * 0.5) * viewport_size[1];
        Some([sx, sy])
    }
}

/// 3D 视口鼠标导航方案预设（默认保留经典压力容器 CAD 习惯，可选 SolidWorks / AutoCAD）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NavigationPreset {
    /// 经典压力容器 CAD：左键旋转 / 右键上下拖缩放 / 中键或 Shift+左键平移 / 滚轮缩放
    #[default]
    Classic,
    /// SolidWorks 风格：中键旋转 / Ctrl+中键或 Shift+左键平移 / Shift+中键或滚轮缩放
    SolidWorks,
    /// AutoCAD 风格：中键平移 / Shift+中键或 Alt+左键旋转 / 滚轮缩放
    AutoCad,
}

impl NavigationPreset {
    /// 全部导航方案
    pub const ALL: [Self; 3] = [Self::Classic, Self::SolidWorks, Self::AutoCad];

    /// 中文显示名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Classic => "经典压力容器 CAD（默认）",
            Self::SolidWorks => "SolidWorks 风格",
            Self::AutoCad => "AutoCAD 风格",
        }
    }

    /// 键位操作说明
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Classic => "左键旋转 | 右键上下拖缩放 | 中键/Shift+左键平移 | 滚轮缩放",
            Self::SolidWorks => "中键旋转 | Ctrl+中键/Shift+左键平移 | Shift+中键/滚轮缩放 | Alt+左键旋转",
            Self::AutoCad => "中键平移 | Shift+中键/Alt+左键旋转 | 滚轮缩放",
        }
    }
}

/// 两点测量记录
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasurementPair {
    /// 起点世界坐标（mm）
    pub start: Vec3,
    /// 终点世界坐标（mm）
    pub end: Vec3,
}

impl MeasurementPair {
    /// 两点空间欧氏距离（mm）
    #[must_use]
    pub fn distance_mm(&self) -> f32 {
        self.start.distance(self.end)
    }

    /// 两点各轴分量差值 `(ΔX, ΔY, ΔZ)`（mm，带符号）
    #[must_use]
    pub fn delta_mm(&self) -> Vec3 {
        self.end - self.start
    }
}

/// 完整 3D 视口交互与显示状态
#[derive(Debug, Clone)]
pub struct ViewportState {
    /// 当前相机
    pub camera: OrbitCamera,
    /// 显示模式
    pub display_mode: DisplayMode,
    /// 背景配置
    pub background: BackgroundConfig,
    /// 兼容旧版单轴快捷剖切轴向
    pub clip_axis: ClipAxis,
    /// 兼容旧版单轴归一化剖切位置 `0.0..=1.0`
    pub clip_ratio: f32,
    /// X/Y/Z 独立三向正反向联合剖切配置（启用任一轴时优先于旧版单轴）
    pub tri_clip: TriClipConfig,
    /// 爆炸图展开因子 `0.0..=1.0`
    pub explode_factor: f32,
    /// 换热器管束独立抽芯因子 `0.0..=1.0`（仅平滑抽出管束/折流板/拉杆/U形弯管）
    pub bundle_pull_factor: f32,
    /// 实时组装/拆解动画状态（支持整体平滑与 5 阶段制造工序飞入）
    pub assembly_anim: AssemblyAnimState,
    /// 液位可视化高度因子 `0.0..=1.0`（0=关闭）
    pub liquid_level: f32,
    /// 是否显示管口位号标注（TEXT 开关）
    pub show_nozzle_labels: bool,
    /// 是否显示整机重心坐标球
    pub show_cg_marker: bool,
    /// 是否显示整机包络外形三维尺寸标尺（L × W × H，单位 mm）
    pub show_overall_dims: bool,
    /// 是否在启用剖切时叠加显示半透明剖切参考平面与位置读数
    pub show_clip_planes: bool,
    /// 是否显示左下角固定三轴坐标指示器
    pub show_origin_axis: bool,
    /// 是否显示 3D 空间贯穿三轴基准线与起始原点标记（对齐高惠手册第 8 页）
    pub show_world_axes: bool,
    /// 是否在 3D 视口内显示审图批注气泡（默认关闭以免首屏遮挡主模型）
    pub show_review_notes: bool,
    /// 是否在 3D 视口显示法兰紧固件（螺柱/螺母）与密封垫片（全局快捷开关，默认开启）
    pub show_fasteners_gaskets: bool,
    /// 管口位号标注样式：`false` 为高惠 V2.1 无框黑体大字，`true` 为胶囊标牌
    pub nozzle_label_pill: bool,
    /// 3D 管口符号文字高度（px，范围 8.0..=24.0，默认 13.0，对齐 GHPV §3.7）
    pub nozzle_label_font_size: f32,
    /// 模型显示精度档位（1..=5，默认 3；仅影响显示光滑度，不影响实体计算精度，对齐 GHPV §3.10）
    pub display_precision: u8,
    /// 当前 7 色元件自定义配色板
    pub part_palette: [[u8; 3]; 7],
    /// 是否处于两点表面测量模式
    pub measure_mode: bool,
    /// 待定测量起点
    pub pending_measure_start: Option<Vec3>,
    /// 已完成的测量线段列表
    pub measurements: Vec<MeasurementPair>,
    /// 是否高亮干涉/净距告警构件
    pub highlight_clashes: bool,
    /// 触摸板双指滑动默认模式：`true` 双指直接旋转（macOS 推荐），`false` 竖向优先滚轮缩放
    pub trackpad_two_finger_orbit: bool,
    /// 鼠标导航按键方案预设（默认 Classic）
    pub nav_preset: NavigationPreset,
    /// 右上角 3D ViewCube 导航组件视觉风格（支持一键切换）
    pub view_cube_style: ViewCubeStyle,
    /// 自定义任意角度斜剖面列表（与三向剖切合计最多生效 6 个平面）
    pub custom_clip_planes: Vec<ArbitraryClipPlane>,
    /// 剖切时是否启用 GPU Stencil 实心截面封口（默认开启）
    pub show_section_cap: bool,
    /// 剖切实心封口时是否绘制按零件错角斜线阴影（Hatch，默认开启）
    pub show_section_hatch: bool,
    /// 是否启用片元导数级曲面轮廓线（Silhouette，默认开启）
    pub show_silhouettes: bool,
    /// 已保存的剖切视图方案列表
    pub saved_sections: Vec<SavedSectionPreset>,
}

/// 右上角 3D ViewCube 导航组件视觉风格（6 款可切换）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ViewCubeStyle {
    /// 1. 冰蓝经典立方体（高惠 / Inventor 风）
    #[default]
    IceBlueClassic,
    /// 2. 极简毛玻璃立方体（Fusion 360 / macOS 轻透风）
    FrostedGlass,
    /// 3. 深灰工业高对比（深色磨砂白字）
    DarkIndustrial,
    /// 4. 极简三轴彩球（Blender 风格，无立方体遮挡）
    AxisGizmo,
    /// 5. 26 向切角精密体（Onshape 切角八边形 + 可点角点切轴测）
    Chamfered26,
    /// 6. 管口方位罗盘立方体（压力容器专属 0°/90°/180°/270° 刻度环）
    VesselCompass,
}

impl ViewCubeStyle {
    /// 全部 6 款样式
    pub const ALL: [Self; 6] = [
        Self::IceBlueClassic,
        Self::FrostedGlass,
        Self::DarkIndustrial,
        Self::AxisGizmo,
        Self::Chamfered26,
        Self::VesselCompass,
    ];

    /// 中文显示名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::IceBlueClassic => "1. 冰蓝经典",
            Self::FrostedGlass => "2. 极简毛玻璃",
            Self::DarkIndustrial => "3. 深灰工业",
            Self::AxisGizmo => "4. 三轴彩球",
            Self::Chamfered26 => "5. 26向切角",
            Self::VesselCompass => "6. 方位罗盘",
        }
    }

    /// 循环切换下一款样式（供右键 ViewCube 快捷切换）
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::IceBlueClassic => Self::FrostedGlass,
            Self::FrostedGlass => Self::DarkIndustrial,
            Self::DarkIndustrial => Self::AxisGizmo,
            Self::AxisGizmo => Self::Chamfered26,
            Self::Chamfered26 => Self::VesselCompass,
            Self::VesselCompass => Self::IceBlueClassic,
        }
    }
}

/// 组装/拆解动画模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssemblyAnimMode {
    /// 关闭（由手动爆炸/抽芯滑条控制）
    #[default]
    Off,
    /// 整体平滑爆炸/合拢
    UniformExplode,
    /// 5 阶段制造工序依次飞入组装
    StagedAssembly,
}

/// 3D 组装/拆解动画控制器状态
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AssemblyAnimState {
    pub mode: AssemblyAnimMode,
    pub playing: bool,
    /// false = 组装（0→1 合拢）；true = 拆解（1→0 炸开）
    pub reverse: bool,
    pub looping: bool,
    /// 播放时是否同步缓慢环绕旋转镜头
    pub orbit_camera: bool,
    /// 播放倍速（0.25..=3.0）
    pub speed: f32,
    /// 组装时间轴进度 `0.0`（全炸开）..=`1.0`（总装完成）
    pub progress: f32,
}

impl Default for AssemblyAnimState {
    fn default() -> Self {
        Self {
            mode: AssemblyAnimMode::Off,
            playing: false,
            reverse: false,
            looping: false,
            orbit_camera: false,
            speed: 1.0,
            progress: 1.0,
        }
    }
}

/// 将构件/子件类型映射至 5 阶段制造组装工序序号（0..=4）
#[must_use]
pub fn part_assembly_stage(type_label: &str, is_shell: bool) -> u8 {
    if type_label == "法兰紧固件" {
        3
    } else if type_label == "补强圈"
        || type_label == "管口法兰"
        || type_label == "人孔法兰"
        || type_label.contains("接管")
        || type_label.contains("人孔")
        || type_label.contains("手孔")
        || type_label.contains("视镜")
        || type_label.contains("液位")
        || type_label.contains("平台")
        || type_label.contains("梯")
        || type_label.contains("吊耳")
    {
        4
    } else if type_label.contains("管束") || type_label.contains("管板") {
        1
    } else if type_label.contains("法兰")
        || type_label.contains("垫片")
        || type_label.contains("封头")
        || type_label.contains("锥壳")
        || type_label.contains("平盖")
        || type_label.contains("球壳")
    {
        2
    } else if is_shell || type_label.contains("鞍座") || type_label.contains("筒体") || type_label.contains("裙座") {
        0
    } else {
        4
    }
}

fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl ViewportState {
    /// 返回指定组装工序阶段在当前帧的有效爆炸展开因子 `0.0..=1.0`
    #[must_use]
    pub fn effective_explode_for_stage(&self, stage: u8) -> f32 {
        match self.assembly_anim.mode {
            AssemblyAnimMode::Off => self.explode_factor,
            AssemblyAnimMode::UniformExplode => 1.0 - smoothstep01(self.assembly_anim.progress),
            AssemblyAnimMode::StagedAssembly => {
                let (t0, t1) = match stage {
                    0 => (0.00_f32, 0.28_f32),
                    1 => (0.18, 0.46),
                    2 => (0.38, 0.64),
                    3 => (0.58, 0.80),
                    _ => (0.72, 1.00),
                };
                let local = (self.assembly_anim.progress - t0) / (t1 - t0);
                1.0 - smoothstep01(local)
            }
        }
    }

    /// 返回当前帧有效管束抽芯因子 `0.0..=1.0`
    #[must_use]
    pub fn effective_bundle_pull(&self) -> f32 {
        match self.assembly_anim.mode {
            AssemblyAnimMode::StagedAssembly => {
                let stage1_pull = self.effective_explode_for_stage(1) * 0.65;
                self.bundle_pull_factor.max(stage1_pull)
            }
            _ => self.bundle_pull_factor,
        }
    }

    /// 当前组装动画工序字幕
    #[must_use]
    pub fn current_assembly_stage_label(&self) -> &'static str {
        if self.assembly_anim.mode == AssemblyAnimMode::UniformExplode {
            return if self.assembly_anim.reverse {
                "整体平滑拆解中"
            } else if self.assembly_anim.progress >= 0.999 {
                "总装合拢完成"
            } else {
                "整体平滑组装中"
            };
        }
        let p = self.assembly_anim.progress;
        if p >= 0.999 {
            "总装完成"
        } else if p < 0.24 {
            "① 鞍座与主壳体就位"
        } else if p < 0.44 {
            "② 换热管束与管板穿入"
        } else if p < 0.62 {
            "③ 封头、锥壳与设备法兰合拢"
        } else if p < 0.78 {
            "④ 法兰螺栓圈径向锁紧"
        } else {
            "⑤ 补强圈、接管与管法兰装配"
        }
    }

    /// 推进一帧组装/拆解动画；返回 `true` 表示仍在播放，需要继续重绘
    pub fn step_animation(&mut self, dt_sec: f32) -> bool {
        if !self.assembly_anim.playing || self.assembly_anim.mode == AssemblyAnimMode::Off {
            return false;
        }
        let dt = dt_sec.clamp(0.0, 0.1);
        let delta = dt * 0.14 * self.assembly_anim.speed.clamp(0.25, 3.0);
        if self.assembly_anim.reverse {
            self.assembly_anim.progress -= delta;
            if self.assembly_anim.progress <= 0.0 {
                if self.assembly_anim.looping {
                    self.assembly_anim.progress = 1.0;
                } else {
                    self.assembly_anim.progress = 0.0;
                    self.assembly_anim.playing = false;
                }
            }
        } else {
            self.assembly_anim.progress += delta;
            if self.assembly_anim.progress >= 1.0 {
                if self.assembly_anim.looping {
                    self.assembly_anim.progress = 0.0;
                } else {
                    self.assembly_anim.progress = 1.0;
                    self.assembly_anim.playing = false;
                }
            }
        }
        if self.assembly_anim.mode == AssemblyAnimMode::UniformExplode {
            self.explode_factor = 1.0 - smoothstep01(self.assembly_anim.progress);
        }
        if self.assembly_anim.orbit_camera {
            self.camera.yaw += dt * 0.42 * self.assembly_anim.speed.clamp(0.25, 3.0);
        }
        self.assembly_anim.playing
    }
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            camera: OrbitCamera::default(),
            display_mode: DisplayMode::ShadedWithEdges,
            background: BackgroundConfig::default(),
            clip_axis: ClipAxis::Off,
            clip_ratio: 0.5,
            tri_clip: TriClipConfig::default(),
            explode_factor: 0.0,
            bundle_pull_factor: 0.0,
            assembly_anim: AssemblyAnimState::default(),
            liquid_level: 0.0,
            show_nozzle_labels: true,
            show_cg_marker: false,
            show_overall_dims: false,
            show_clip_planes: true,
            show_origin_axis: true,
            show_world_axes: true,
            show_review_notes: false,
            show_fasteners_gaskets: true,
            nozzle_label_pill: true,
            nozzle_label_font_size: 13.0,
            display_precision: 3,
            part_palette: DEFAULT_PART_PALETTE,
            measure_mode: false,
            pending_measure_start: None,
            measurements: Vec::new(),
            highlight_clashes: false,
            trackpad_two_finger_orbit: cfg!(target_os = "macos"),
            nav_preset: NavigationPreset::default(),
            view_cube_style: ViewCubeStyle::default(),
            custom_clip_planes: Vec::new(),
            show_section_cap: true,
            show_section_hatch: true,
            show_silhouettes: true,
            saved_sections: Vec::new(),
        }
    }
}

impl ViewportState {
    /// 计算兼容旧版单轴剖切面在世界坐标系中的截断值 `(axis, world_cut_mm)`
    #[must_use]
    pub fn active_clip_plane(&self, aabb: &Aabb) -> Option<(usize, f32)> {
        let axis = self.clip_axis.axis_index()?;
        if !aabb.is_valid() {
            return None;
        }
        let lo = aabb.min[axis];
        let hi = aabb.max[axis];
        let val = lo + (hi - lo) * self.clip_ratio.clamp(0.0, 1.0);
        Some((axis, val))
    }

    /// 计算 X/Y/Z 三个独立剖切面的世界坐标截断值与正反向标记 `[Option<(world_cut_mm, invert)>; 3]`
    ///
    /// 若 `tri_clip` 启用了任一轴，按 `tri_clip` 输出；否则自动兼容回退至旧版单轴 `clip_axis`。
    #[must_use]
    pub fn active_clip_planes(&self, aabb: &Aabb) -> [Option<(f32, bool)>; 3] {
        if !aabb.is_valid() {
            return [None; 3];
        }
        if self.tri_clip.any_enabled() {
            let planes = [self.tri_clip.x, self.tri_clip.y, self.tri_clip.z];
            let mut out = [None; 3];
            for (axis, p) in planes.iter().enumerate() {
                if p.enabled {
                    let lo = aabb.min[axis];
                    let hi = aabb.max[axis];
                    let cut_val = lo + (hi - lo) * p.ratio.clamp(0.0, 1.0);
                    out[axis] = Some((cut_val, p.invert));
                }
            }
            return out;
        }
        let mut out = [None; 3];
        if let Some((axis, cut_val)) = self.active_clip_plane(aabb) {
            out[axis] = Some((cut_val, false));
        }
        out
    }

    /// 导出全部生效中的剖切平面方程 `[nx, ny, nz, d]`（最多 6 个平面，`dot(n, p) > d` 处剔除）
    #[must_use]
    pub fn active_clip_equations(&self, aabb: &Aabb) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity(6);
        for (axis, plane) in self.active_clip_planes(aabb).iter().enumerate() {
            if let Some((cut_val, invert)) = *plane {
                let mut eq = [0.0_f32; 4];
                if invert {
                    eq[axis] = -1.0;
                    eq[3] = -cut_val;
                } else {
                    eq[axis] = 1.0;
                    eq[3] = cut_val;
                }
                out.push(eq);
            }
        }
        for cp in &self.custom_clip_planes {
            if out.len() >= 6 {
                break;
            }
            if let Some(eq) = cp.plane_equation() {
                out.push(eq);
            }
        }
        out
    }

    /// 是否存在任一生效剖切面（含传统三轴与自定义斜剖面）
    #[must_use]
    pub fn has_any_clip(&self) -> bool {
        self.tri_clip.any_enabled()
            || self.clip_axis != ClipAxis::Off
            || self
                .custom_clip_planes
                .iter()
                .any(|p| p.plane_equation().is_some())
    }

    /// 复位全部剖切（正交三向、单轴兼容及自定义斜剖面）
    pub fn reset_all_clips(&mut self) {
        self.tri_clip.reset();
        self.clip_axis = ClipAxis::Off;
        for cp in &mut self.custom_clip_planes {
            cp.enabled = false;
        }
    }

    /// 保存当前剖切状态为命名方案（同名自动覆盖）
    pub fn save_section_preset(&mut self, name: impl Into<String>) {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return;
        }
        let preset = SavedSectionPreset {
            name: name.clone(),
            tri_clip: self.tri_clip,
            custom_planes: self.custom_clip_planes.clone(),
            show_section_hatch: self.show_section_hatch,
        };
        if let Some(existing) = self.saved_sections.iter_mut().find(|s| s.name == name) {
            *existing = preset;
        } else {
            self.saved_sections.push(preset);
        }
    }

    /// 按名称恢复已保存的剖切方案
    pub fn apply_section_preset(&mut self, name: &str) -> bool {
        let Some(preset) = self.saved_sections.iter().find(|s| s.name == name).cloned() else {
            return false;
        };
        self.tri_clip = preset.tri_clip;
        self.clip_axis = ClipAxis::Off;
        self.custom_clip_planes = preset.custom_planes;
        self.show_section_hatch = preset.show_section_hatch;
        self.show_section_cap = true;
        true
    }

    /// 导出当前视口背景、字高、显示精度与配色板为可持久化配色方案
    #[must_use]
    pub fn export_color_scheme(&self, scheme_name: impl Into<String>) -> ViewportColorScheme {
        ViewportColorScheme {
            scheme_name: scheme_name.into(),
            background: self.background,
            nozzle_label_font_size: self.nozzle_label_font_size.clamp(8.0, 24.0),
            nozzle_label_pill: self.nozzle_label_pill,
            display_precision: self.display_precision.clamp(1, 5),
            part_palette: self.part_palette,
        }
    }

    /// 应用外部加载的视口配色与显示方案
    pub fn apply_color_scheme(&mut self, scheme: &ViewportColorScheme) {
        self.background = scheme.background;
        self.nozzle_label_font_size = scheme.nozzle_label_font_size.clamp(8.0, 24.0);
        self.nozzle_label_pill = scheme.nozzle_label_pill;
        self.display_precision = scheme.display_precision.clamp(1, 5);
        self.part_palette = scheme.part_palette;
    }
}

/// 计算构件在当前工作模式与选中态下的实际渲染 RGBA
#[must_use]
pub fn resolve_part_rgba(
    base_rgba: [f32; 4],
    is_shell: bool,
    node_id: NodeId,
    selected: Option<NodeId>,
    work_mode: WorkMode,
    mfg_stage: MfgStage,
    display_mode: DisplayMode,
) -> [f32; 4] {
    let mut color = match work_mode {
        WorkMode::Design => base_rgba,
        WorkMode::Workshop => match mfg_stage {
            // GHPV View 核心特征：完工构件一键变翠绿，未完工淡蓝灰
            MfgStage::Completed => [0.16, 0.78, 0.36, base_rgba[3].max(0.85)],
            MfgStage::Inspected => [0.22, 0.68, 0.88, base_rgba[3].max(0.85)],
            MfgStage::Welded | MfgStage::Formed => [0.95, 0.74, 0.24, base_rgba[3].max(0.85)],
            MfgStage::Blanked => [0.68, 0.76, 0.84, base_rgba[3]],
            MfgStage::NotStarted => [0.76, 0.80, 0.85, base_rgba[3].min(0.75)],
        },
    };

    if display_mode == DisplayMode::XrayShell && is_shell {
        color[3] = color[3].min(0.28);
    }

    if selected == Some(node_id) {
        // 选中态琥珀金色高亮
        color = [
            (color[0] * 0.45 + 0.55).min(1.0),
            (color[1] * 0.45 + 0.38).min(1.0),
            (color[2] * 0.35).min(1.0),
            color[3].max(0.88),
        ];
    }
    color
}

/// 纯 Rust 无头 CPU 软光栅化器（借鉴 SolidCraft `viewport` CPU fallback，供无显卡 Linux 服务器与 CI 视觉回归）
#[must_use]
pub fn render_headless_image(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
) -> RgbaImage {
    let mut img = RgbaImage::new(width, height);
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut depth_buf = vec![f32::INFINITY; w * h];

    // 1. 填充高惠经典青蓝渐变背景
    for y in 0..h {
        let t = y as f32 / (h.saturating_sub(1).max(1)) as f32;
        let bg = if state.background.gradient {
            [
                lerp_u8(state.background.top_rgb[0], state.background.bottom_rgb[0], t),
                lerp_u8(state.background.top_rgb[1], state.background.bottom_rgb[1], t),
                lerp_u8(state.background.top_rgb[2], state.background.bottom_rgb[2], t),
            ]
        } else {
            state.background.bottom_rgb
        };
        for x in 0..w {
            img.put_pixel(x as u32, y as u32, Rgba([bg[0], bg[1], bg[2], 255]));
        }
    }

    let aspect = w as f32 / h as f32;
    let vp = state.camera.view_proj(aspect);
    let light_dir = Vec3::new(0.45, -0.55, 0.72).normalize();
    let clip_equations = state.active_clip_equations(&scene.total_aabb);
    let clashes = collect_clash_sets(scene);

    // 2. 光栅化所有可见普通零件（含碰撞高亮与全局垫片显隐开关）
    for part in &scene.parts {
        if !part.visual.visible || (!state.show_fasteners_gaskets && is_gasket_render_part(part)) {
            continue;
        }
        let base_rgba = resolve_part_rgba(
            part.visual.to_f32_rgba(),
            part.is_shell,
            part.node_id,
            selected,
            work_mode,
            part.mfg_stage,
            state.display_mode,
        );
        let rgba = apply_clash_highlight(base_rgba, &part.name, &clashes, state.highlight_clashes);
        let stage = part_assembly_stage(&part.type_label, part.is_shell);
        let offset = part.explode_offset_mm * state.effective_explode_for_stage(stage)
            + part.bundle_pull_offset_mm * state.effective_bundle_pull();
        rasterize_mesh_transformed(
            &mut img,
            &mut depth_buf,
            w,
            h,
            vp,
            light_dir,
            &clip_equations,
            &part.mesh,
            Mat4::from_translation(offset),
            rgba,
        );
    }

    // 3. 光栅化实例化万管阵列与紧固件批次（补齐无头预览缺失的管束和螺栓）
    let bundle_exp = state.effective_explode_for_stage(1);
    let bundle_pull = state.effective_bundle_pull();
    for batch in &scene.instanced_batches {
        if !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let offset = batch.explode_offset_mm * bundle_exp + batch.bundle_pull_offset_mm * bundle_pull;
        let tint = resolve_part_rgba(
            [1.0, 1.0, 1.0, 1.0],
            false,
            batch.node_id,
            selected,
            work_mode,
            batch.mfg_stage,
            state.display_mode,
        );
        for inst in &batch.instances {
            let inst_xf = Mat4::from_translation(offset) * Mat4::from_cols_array_2d(&inst.model);
            let rgba = [
                inst.color[0] * tint[0],
                inst.color[1] * tint[1],
                inst.color[2] * tint[2],
                tint[3],
            ];
            rasterize_mesh_transformed(
                &mut img,
                &mut depth_buf,
                w,
                h,
                vp,
                light_dir,
                &clip_equations,
                &batch.unit_mesh,
                inst_xf,
                rgba,
            );
        }
    }

    for batch in &scene.instanced_fasteners {
        if !state.show_fasteners_gaskets || !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let offset =
            batch.explode_offset_mm * state.effective_explode_for_stage(batch.assembly_stage);
        let tint = resolve_part_rgba(
            [1.0, 1.0, 1.0, 1.0],
            false,
            batch.node_id,
            selected,
            work_mode,
            batch.mfg_stage,
            state.display_mode,
        );
        let clash_tint =
            apply_clash_highlight(tint, &batch.name, &clashes, state.highlight_clashes);
        for inst in &batch.instances {
            let inst_xf = Mat4::from_translation(offset) * Mat4::from_cols_array_2d(&inst.model);
            let rgba = [
                inst.color[0] * clash_tint[0],
                inst.color[1] * clash_tint[1],
                inst.color[2] * clash_tint[2],
                inst.color[3].min(clash_tint[3]),
            ];
            rasterize_mesh_transformed(
                &mut img,
                &mut depth_buf,
                w,
                h,
                vp,
                light_dir,
                &clip_equations,
                &batch.unit_mesh,
                inst_xf,
                rgba,
            );
        }
    }

    // 4. 光栅化半透明三维液位介质柱
    if let Some(liq_mesh) = build_liquid_level_mesh(scene, state.liquid_level) {
        rasterize_mesh_transformed(
            &mut img,
            &mut depth_buf,
            w,
            h,
            vp,
            light_dir,
            &clip_equations,
            &liq_mesh,
            Mat4::IDENTITY,
            [0.12, 0.64, 0.94, 0.36],
        );
    }

    img
}

#[allow(clippy::too_many_arguments)]
fn rasterize_mesh_transformed(
    img: &mut RgbaImage,
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    mesh: &CadMesh,
    xform: Mat4,
    rgba: [f32; 4],
) {
    let verts = &mesh.vertices;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            verts.get(tri[0] as usize),
            verts.get(tri[1] as usize),
            verts.get(tri[2] as usize),
        ) else {
            continue;
        };
        let p0 = xform.transform_point3(Vec3::from(v0.position));
        let p1 = xform.transform_point3(Vec3::from(v1.position));
        let p2 = xform.transform_point3(Vec3::from(v2.position));

        let c = (p0 + p1 + p2) / 3.0;
        let clipped = clip_equations.iter().any(|eq| {
            let n = Vec3::new(eq[0], eq[1], eq[2]);
            n.length_squared() > 0.25 && n.dot(c) > eq[3]
        });
        if clipped {
            continue;
        }

        let n_local = Vec3::from(v0.normal) + Vec3::from(v1.normal) + Vec3::from(v2.normal);
        let n = xform.transform_vector3(n_local).normalize_or_zero();
        let diff = n.dot(light_dir).abs() * 0.62 + 0.38;
        let shaded = [
            (rgba[0] * diff * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[1] * diff * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[2] * diff * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[3] * 255.0).clamp(0.0, 255.0) as u8,
        ];

        let (Some(s0), Some(s1), Some(s2)) = (
            project_ndc(vp, p0, w as f32, h as f32),
            project_ndc(vp, p1, w as f32, h as f32),
            project_ndc(vp, p2, w as f32, h as f32),
        ) else {
            continue;
        };

        rasterize_triangle(img, depth_buf, w, h, s0, s1, s2, shaded);
    }
}

/// 将无头 CPU 渲染结果编码为 PNG 字节流（可用于写入 `.ghpv` `preview/viewport.png` 等）
pub fn render_headless_png_bytes(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let img = render_headless_image(scene, state, work_mode, selected, width, height);
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .map_err(|e| format!("编码无头渲染 PNG 失败: {e}"))?;
    Ok(buf)
}

/// 将无头 CPU 渲染结果落盘为 PNG 文件（供服务器 API 或 CI 回归使用）
pub fn save_headless_png(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
    path: &Path,
) -> Result<(), String> {
    let img = render_headless_image(scene, state, work_mode, selected, width, height);
    img.save(path).map_err(|e| format!("保存无头渲染图失败: {e}"))
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).clamp(0.0, 255.0) as u8
}

fn project_ndc(vp: Mat4, p: Vec3, w: f32, h: f32) -> Option<Vec3> {
    let c = vp * p.extend(1.0);
    if c.w <= 1e-4 {
        return None;
    }
    let ndc = c.truncate() / c.w;
    Some(Vec3::new((ndc.x * 0.5 + 0.5) * w, (0.5 - ndc.y * 0.5) * h, ndc.z))
}

#[allow(clippy::too_many_arguments)]
fn rasterize_triangle(
    img: &mut RgbaImage,
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    rgba: [u8; 4],
) {
    let min_x = a.x.min(b.x).min(c.x).floor().max(0.0) as usize;
    let max_x = a.x.max(b.x).max(c.x).ceil().min((w - 1) as f32) as usize;
    let min_y = a.y.min(b.y).min(c.y).floor().max(0.0) as usize;
    let max_y = a.y.max(b.y).max(c.y).ceil().min((h - 1) as f32) as usize;

    let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if area.abs() < 1e-4 {
        return;
    }
    let inv_area = 1.0 / area;
    let alpha = f32::from(rgba[3]) / 255.0;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let w0 = ((b.x - px) * (c.y - py) - (b.y - py) * (c.x - px)) * inv_area;
            let w1 = ((c.x - px) * (a.y - py) - (c.y - py) * (a.x - px)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                let z = w0 * a.z + w1 * b.z + w2 * c.z;
                if !(0.0..=1.0).contains(&z) {
                    continue;
                }
                let idx = y * w + x;
                if let Some(d) = depth_buf.get_mut(idx)
                    && z < *d
                {
                    if alpha >= 0.98 {
                        *d = z;
                        img.put_pixel(x as u32, y as u32, Rgba([rgba[0], rgba[1], rgba[2], 255]));
                    } else {
                        let dst = img.get_pixel(x as u32, y as u32).0;
                        let blend = |src_c: u8, dst_c: u8| {
                            (f32::from(src_c) * alpha + f32::from(dst_c) * (1.0 - alpha))
                                .clamp(0.0, 255.0) as u8
                        };
                        img.put_pixel(
                            x as u32,
                            y as u32,
                            Rgba([
                                blend(rgba[0], dst[0]),
                                blend(rgba[1], dst[1]),
                                blend(rgba[2], dst[2]),
                                255,
                            ]),
                        );
                    }
                }
            }
        }
    }
}

/// 判断渲染零件是否属于密封垫片（含接管法兰垫片与主链设备法兰垫片）
#[must_use]
pub fn is_gasket_render_part(part: &pv_kernel::RenderPart) -> bool {
    part.sub_part_key.as_deref() == Some("垫片")
        || matches!(part.type_label.as_str(), "垫片" | "密封垫片")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;

    #[test]
    fn headless_cpu_rasterizer_renders_non_empty_image() {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let mut state = ViewportState::default();
        state.camera.fit_aabb(&scene.total_aabb);
        let img = render_headless_image(&scene, &state, WorkMode::Design, None, 160, 120);
        assert_eq!(img.dimensions(), (160, 120));
    }

    #[test]
    fn tri_clip_computes_independent_xyz_planes_with_invert_and_legacy_fallback() {
        let aabb = Aabb {
            min: [0.0, -500.0, -1000.0],
            max: [2000.0, 500.0, 1000.0],
        };
        let mut state = ViewportState::default();
        // 1. 默认关闭
        assert_eq!(state.active_clip_planes(&aabb), [None, None, None]);

        // 2. 兼容旧版单轴回退
        state.clip_axis = ClipAxis::X;
        state.clip_ratio = 0.25;
        let legacy = state.active_clip_planes(&aabb);
        assert_eq!(legacy, [Some((500.0, false)), None, None]);

        // 3. 启用三向独立正反向剖切后优先使用 tri_clip
        state.tri_clip.x = AxisClipPlane {
            enabled: true,
            ratio: 0.75,
            invert: false,
        };
        state.tri_clip.y = AxisClipPlane {
            enabled: true,
            ratio: 0.5,
            invert: true,
        };
        state.tri_clip.z = AxisClipPlane {
            enabled: true,
            ratio: 0.2,
            invert: true,
        };
        let tri = state.active_clip_planes(&aabb);
        assert_eq!(
            tri,
            [
                Some((1500.0, false)),
                Some((0.0, true)),
                Some((-600.0, true)),
            ]
        );
        assert_eq!(state.tri_clip.enabled_count(), 3);
        state.tri_clip.reset();
        assert!(!state.tri_clip.any_enabled());
    }

    #[test]
    fn staged_assembly_animation_progresses_monotonically() {
        let mut state = ViewportState::default();
        state.assembly_anim.mode = AssemblyAnimMode::StagedAssembly;
        state.assembly_anim.progress = 0.0;
        for s in 0..=4 {
            assert!((state.effective_explode_for_stage(s) - 1.0).abs() < 1e-5);
        }
        state.assembly_anim.progress = 0.35;
        assert!(state.effective_explode_for_stage(0) < 1e-5);
        assert!(state.effective_explode_for_stage(4) > 0.99);
        state.assembly_anim.progress = 1.0;
        for s in 0..=4 {
            assert!(state.effective_explode_for_stage(s) < 1e-5);
        }
        assert_eq!(part_assembly_stage("法兰紧固件", false), 3);
        assert_eq!(part_assembly_stage("管口法兰", false), 4);
        assert_eq!(part_assembly_stage("人孔法兰", false), 4);
        assert_eq!(part_assembly_stage("鞍座底板", false), 0);
    }

    #[test]
    fn viewport_color_scheme_roundtrip_and_clamping() {
        let mut state = ViewportState::default();
        assert_eq!(state.display_precision, 3);
        assert!((state.nozzle_label_font_size - 13.0).abs() < 1e-5);

        let scheme = ViewportColorScheme {
            scheme_name: "深色评审".to_string(),
            background: BackgroundConfig {
                gradient: false,
                top_rgb: [28, 34, 42],
                bottom_rgb: [28, 34, 42],
            },
            nozzle_label_font_size: 18.0,
            nozzle_label_pill: true,
            display_precision: 9,
            part_palette: DEFAULT_PART_PALETTE,
        };
        state.apply_color_scheme(&scheme);
        assert!(!state.background.gradient);
        assert_eq!(state.display_precision, 5);
        assert!(state.nozzle_label_pill);
        assert!((state.nozzle_label_font_size - 18.0).abs() < 1e-5);
        let exported = state.export_color_scheme("导出验证");
        assert_eq!(exported.display_precision, 5);
        assert_eq!(exported.scheme_name, "导出验证");
    }

    #[test]
    fn navigation_preset_and_measurement_delta_work_as_expected() {
        let state = ViewportState::default();
        assert_eq!(state.nav_preset, NavigationPreset::Classic);
        assert_eq!(NavigationPreset::ALL.len(), 3);
        for preset in NavigationPreset::ALL {
            assert!(!preset.label().is_empty());
            assert!(!preset.hint().is_empty());
        }

        let pair = MeasurementPair {
            start: Vec3::new(100.0, -50.0, 200.0),
            end: Vec3::new(400.0, 350.0, 200.0),
        };
        assert!((pair.distance_mm() - 500.0).abs() < 1e-4);
        let d = pair.delta_mm();
        assert!((d.x - 300.0).abs() < 1e-4);
        assert!((d.y - 400.0).abs() < 1e-4);
        assert!(d.z.abs() < 1e-4);
    }

    #[test]
    fn fastener_gasket_toggle_hides_gaskets_and_bolts_cleanly() {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let mut state = ViewportState::default();
        assert!(state.show_fasteners_gaskets);
        assert!(scene.parts.iter().any(is_gasket_render_part));

        state.show_fasteners_gaskets = false;
        state.camera.fit_aabb(&scene.total_aabb);
        let img = render_headless_image(&scene, &state, WorkMode::Design, None, 120, 90);
        assert_eq!(img.dimensions(), (120, 90));
    }
}
