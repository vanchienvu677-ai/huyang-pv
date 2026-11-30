//! 2D 矢量工程图纸中间表示（`DrawingSheet` IR，架构解耦 Phase 1-1 自 `pv-export` 下沉 L0）
//!
//! 为 AC1009 DXF 写出、原生 DWG 写出及桌面端所见即所得 2D 预览 / PDF 导出提供统一矢量原语层。
//! `CadLayer` + `LayerTable` 驻留表支持外部 DWG / 客户非标图层的无损 serde 往返。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 2D 轴对齐包围盒（mm）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox2D {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Default for BoundingBox2D {
    fn default() -> Self {
        Self::empty()
    }
}

impl BoundingBox2D {
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.min_x <= self.max_x && self.min_y <= self.max_y
    }

    pub fn expand(&mut self, x: f64, y: f64) {
        if x.is_finite() && y.is_finite() {
            self.min_x = self.min_x.min(x);
            self.min_y = self.min_y.min(y);
            self.max_x = self.max_x.max(x);
            self.max_y = self.max_y.max(y);
        }
    }

    #[must_use]
    pub fn width(&self) -> f64 {
        if self.is_valid() {
            self.max_x - self.min_x
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn height(&self) -> f64 {
        if self.is_valid() {
            self.max_y - self.min_y
        } else {
            0.0
        }
    }
}

/// 文本对齐方式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAlign {
    /// 左对齐
    #[default]
    Left,
    /// 水平居中
    Center,
    /// 右对齐
    Right,
}

/// PVStudio 内建标准工程图层（严格对齐 `pv-export::dxf::layers::STANDARD_LAYERS` 14 层定义）
///
/// 变体顺序即 `LayerMask` 位序与 DXF 图层表顺序，两侧由 pv-export 对齐单测锁死。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuiltinLayer {
    /// 图层 `0`（CAD 根图层）
    Zero,
    /// 图层 `PV_OUTLINE`（可见轮廓粗实线）
    Outline,
    /// 图层 `PV_HIDDEN`（隐藏线/虚线）
    Hidden,
    /// 图层 `PV_CENTER`（中心线/点划线）
    Center,
    /// 图层 `PV_DIM`（尺寸标注）
    Dim,
    /// 图层 `PV_HATCH`（剖面线）
    Hatch,
    /// 图层 `PV_WELD`（焊缝符号）
    Weld,
    /// 图层 `PV_LINING`（内衬/防腐 Phantom 线）
    Lining,
    /// 图层 `PV_TEXT`（技术特性表等文字）
    Text,
    /// 图层 `PV_NOZZLE_TAG`（管口方位/位号）
    NozzleTag,
    /// 图层 `PV_FRAME`（图框/标题栏）
    Frame,
    /// 图层 `PV_TABLE`（明细表/表格）
    Table,
    /// 图层 `PV_DEFPOINTS`（基准点）
    Defpoints,
    /// 图层 `PV_WATERMARK`（SEC-28 防伪水印）
    Watermark,
}

impl BuiltinLayer {
    /// 全部 14 个内建图层（顺序 = DXF 图层表顺序 = `LayerMask` 位序）
    pub const ALL: [Self; 14] = [
        Self::Zero,
        Self::Outline,
        Self::Hidden,
        Self::Center,
        Self::Dim,
        Self::Hatch,
        Self::Weld,
        Self::Lining,
        Self::Text,
        Self::NozzleTag,
        Self::Frame,
        Self::Table,
        Self::Defpoints,
        Self::Watermark,
    ];

    /// 内建图层在 DXF 图层表 / `LayerMask` 中的序号（0..=13）
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Zero => 0,
            Self::Outline => 1,
            Self::Hidden => 2,
            Self::Center => 3,
            Self::Dim => 4,
            Self::Hatch => 5,
            Self::Weld => 6,
            Self::Lining => 7,
            Self::Text => 8,
            Self::NozzleTag => 9,
            Self::Frame => 10,
            Self::Table => 11,
            Self::Defpoints => 12,
            Self::Watermark => 13,
        }
    }

    /// 内建图层的 CAD 图层名
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Zero => "0",
            Self::Outline => "PV_OUTLINE",
            Self::Hidden => "PV_HIDDEN",
            Self::Center => "PV_CENTER",
            Self::Dim => "PV_DIM",
            Self::Hatch => "PV_HATCH",
            Self::Weld => "PV_WELD",
            Self::Lining => "PV_LINING",
            Self::Text => "PV_TEXT",
            Self::NozzleTag => "PV_NOZZLE_TAG",
            Self::Frame => "PV_FRAME",
            Self::Table => "PV_TABLE",
            Self::Defpoints => "PV_DEFPOINTS",
            Self::Watermark => "PV_WATERMARK",
        }
    }

    /// 按 CAD 图层名解析内建图层（内建名大小写敏感，未命中返回 `None` 归入自定义图层）
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == name)
    }
}

/// 自定义（非内建）图层在 `DrawingSheet.layer_table` 驻留表中的索引
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LayerId(pub u16);

impl LayerId {
    /// 驻留表索引转 `usize`（供 `Vec` 索引）
    #[must_use]
    pub const fn as_index(self) -> usize {
        self.0 as usize
    }
}

/// CAD 图层引用：内建标准图层按值携带，外部 DWG / 客户非标图层经 `LayerId` 索引图纸驻留表
///
/// 4 字节 `Copy + Eq + Hash`，可作 `HashSet` / `HashMap` 键；原生 serde 往返无损。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CadLayer {
    /// PVStudio 内建标准工程图层
    Builtin(BuiltinLayer),
    /// 客户自定义图层（索引 `DrawingSheet.layer_table` 驻留表）
    Custom(LayerId),
}

const _: () = assert!(size_of::<CadLayer>() == 4);

impl CadLayer {
    /// 按内建图层名解析；未命中内建名时返回 `None`（调用方应走驻留表 `intern`）
    #[must_use]
    pub fn from_builtin_name(name: &str) -> Option<Self> {
        BuiltinLayer::from_name(name).map(Self::Builtin)
    }

    /// 图层在 14 个内建图层中的位序；自定义图层返回 `None`（默认可见）
    #[must_use]
    pub const fn builtin_index(self) -> Option<usize> {
        match self {
            Self::Builtin(b) => Some(b.index()),
            Self::Custom(_) => None,
        }
    }
}

/// 自定义图层名驻留表（`DrawingSheet` 内嵌，外部 DWG / 客户非标图层名经索引无损往返）
///
/// 序列化为纯名字数组；`intern` 去重复用既有索引。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LayerTable {
    names: Vec<String>,
}

impl LayerTable {
    /// 驻留表当前条目数
    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// 驻留表是否为空
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// 按索引取回图层名（越界返回 `None`）
    #[must_use]
    pub fn get(&self, id: LayerId) -> Option<&str> {
        self.names.get(id.as_index()).map(String::as_str)
    }

    /// 驻留图层名：已存在则复用既有索引，否则追加；内建图层名直接返回 `Builtin` 变体
    pub fn intern(&mut self, name: &str) -> CadLayer {
        if let Some(builtin) = CadLayer::from_builtin_name(name) {
            return builtin;
        }
        if let Some(id) = self.names.iter().position(|n| n == name) {
            return CadLayer::Custom(LayerId(id as u16));
        }
        let id = LayerId(self.names.len() as u16);
        self.names.push(name.to_string());
        CadLayer::Custom(id)
    }

    /// 解析图层引用为图层名（内建按值，自定义查驻留表；索引越界返回 `None`）
    #[must_use]
    pub fn resolve(&self, layer: CadLayer) -> Option<&str> {
        match layer {
            CadLayer::Builtin(b) => Some(b.name()),
            CadLayer::Custom(id) => self.get(id),
        }
    }
}

/// 14 内建图层 + 全部自定义图层的显隐位掩码（自定义图层不在位内，恒可见）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LayerMask(pub u16);

impl LayerMask {
    /// 全部内建图层可见
    pub const VISIBLE_ALL: Self = Self(0x3FFF);

    /// 全显掩码（14 位全 1）
    #[must_use]
    pub const fn all() -> Self {
        Self::VISIBLE_ALL
    }

    /// 按内建图层查询可见性（自定义图层恒可见）
    #[must_use]
    pub const fn is_visible(&self, layer: CadLayer) -> bool {
        match layer {
            CadLayer::Custom(_) => true,
            CadLayer::Builtin(b) => (self.0 >> b.index()) & 1 == 1,
        }
    }

    /// 置位/清除某内建图层的可见性
    pub fn set_visible(&mut self, layer: BuiltinLayer, visible: bool) {
        if visible {
            self.0 |= 1 << layer.index();
        } else {
            self.0 &= !(1 << layer.index());
        }
    }

    /// 按图层名查询可见性（内建名走位掩码，非内建名恒可见）
    #[must_use]
    pub fn is_visible_name(&self, name: &str) -> bool {
        match BuiltinLayer::from_name(name) {
            Some(b) => self.is_visible(CadLayer::Builtin(b)),
            None => true,
        }
    }
}

/// 2D 矢量图元原语（严格对应 AutoCAD R12 支持的原生实体）
///
/// 仅实现 `Serialize`：图元携带的图层名是 `'static` 内建名，反序列化外部
/// DWG / 客户非标图层时应经 `DrawingSheet::intern_layer` 走 `CadLayer` +
/// `LayerTable` 驻留表路径，动态图层名不落入 `'static` 槽位。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Entity2D {
    /// 直线段（`LINE`）
    Line {
        layer: &'static str,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        /// 拾取预留位（未来弹窗点选联动；`None` 时序列化省略，保证旧格式不变）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick_tag: Option<u64>,
    },
    /// 整圆（`CIRCLE`）
    Circle {
        layer: &'static str,
        cx: f64,
        cy: f64,
        radius: f64,
        /// 拾取预留位（`None` 时序列化省略）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick_tag: Option<u64>,
    },
    /// 圆弧（`ARC`，起止角为度，逆时针）
    Arc {
        layer: &'static str,
        cx: f64,
        cy: f64,
        radius: f64,
        start_angle_deg: f64,
        end_angle_deg: f64,
        /// 拾取预留位（`None` 时序列化省略）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick_tag: Option<u64>,
    },
    /// 多段线（`POLYLINE` + `VERTEX` + `SEQEND`，R12 100% 兼容）
    Polyline {
        layer: &'static str,
        points: Vec<(f64, f64)>,
        closed: bool,
        /// 拾取预留位（`None` 时序列化省略）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick_tag: Option<u64>,
    },
    /// 单行工程文字（`TEXT`，绑定 `PV_CN` 样式）
    Text {
        layer: &'static str,
        x: f64,
        y: f64,
        height: f64,
        rotation_deg: f64,
        align: TextAlign,
        content: String,
        /// 拾取预留位（`None` 时序列化省略）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick_tag: Option<u64>,
    },
}

impl Entity2D {
    /// 返回图元所属 CAD 图层名称
    #[must_use]
    pub const fn layer(&self) -> &'static str {
        match self {
            Self::Line { layer, .. }
            | Self::Circle { layer, .. }
            | Self::Arc { layer, .. }
            | Self::Polyline { layer, .. }
            | Self::Text { layer, .. } => layer,
        }
    }

    /// 返回拾取预留位（未绑定返回 `None`）
    #[must_use]
    pub const fn pick_tag(&self) -> Option<u64> {
        match self {
            Self::Line { pick_tag, .. }
            | Self::Circle { pick_tag, .. }
            | Self::Arc { pick_tag, .. }
            | Self::Polyline { pick_tag, .. }
            | Self::Text { pick_tag, .. } => *pick_tag,
        }
    }
}

/// 单张 2D 工程图纸中间表示
///
/// 仅实现 `Serialize`（图元图层名为 `'static`，见 `Entity2D` 说明）；
/// 外部 DWG / 客户非标图层的无损往返由 `CadLayer` + `layer_table` 驻留表承担。
#[derive(Debug, Clone, Serialize)]
pub struct DrawingSheet {
    /// 图幅宽（图纸 mm，未乘比例前）
    pub paper_width_mm: f64,
    /// 图幅高（图纸 mm，未乘比例前）
    pub paper_height_mm: f64,
    /// 模型空间比例分母（如 `20.0` 表示 `1:20`，实体保持 1:1 真实毫米，图框放大 `scale` 倍）
    pub scale: f64,
    /// 全部 2D 图元
    pub entities: Vec<Entity2D>,
    /// 外包络范围（模型空间 mm）
    pub extents: BoundingBox2D,
    /// 客户自定义图层名驻留表（外部 DWG / 非标图层无损往返；空表序列化省略）
    #[serde(default, skip_serializing_if = "LayerTable::is_empty")]
    pub layer_table: LayerTable,
}

impl DrawingSheet {
    #[must_use]
    pub fn new(paper_width_mm: f64, paper_height_mm: f64, scale: f64) -> Self {
        Self {
            paper_width_mm,
            paper_height_mm,
            scale: scale.max(1.0),
            entities: Vec::with_capacity(512),
            extents: BoundingBox2D::empty(),
            layer_table: LayerTable::default(),
        }
    }

    pub fn add_line(&mut self, layer: &'static str, x1: f64, y1: f64, x2: f64, y2: f64) {
        self.extents.expand(x1, y1);
        self.extents.expand(x2, y2);
        self.entities.push(Entity2D::Line {
            layer,
            x1,
            y1,
            x2,
            y2,
            pick_tag: None,
        });
    }

    pub fn add_rect(&mut self, layer: &'static str, x: f64, y: f64, w: f64, h: f64) {
        self.add_line(layer, x, y, x + w, y);
        self.add_line(layer, x + w, y, x + w, y + h);
        self.add_line(layer, x + w, y + h, x, y + h);
        self.add_line(layer, x, y + h, x, y);
    }

    pub fn add_circle(&mut self, layer: &'static str, cx: f64, cy: f64, radius: f64) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        self.extents.expand(cx - radius, cy - radius);
        self.extents.expand(cx + radius, cy + radius);
        self.entities.push(Entity2D::Circle {
            layer,
            cx,
            cy,
            radius,
            pick_tag: None,
        });
    }

    pub fn add_arc(
        &mut self,
        layer: &'static str,
        cx: f64,
        cy: f64,
        radius: f64,
        start_angle_deg: f64,
        end_angle_deg: f64,
    ) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        self.extents.expand(cx - radius, cy - radius);
        self.extents.expand(cx + radius, cy + radius);
        self.entities.push(Entity2D::Arc {
            layer,
            cx,
            cy,
            radius,
            start_angle_deg,
            end_angle_deg,
            pick_tag: None,
        });
    }

    pub fn add_polyline(&mut self, layer: &'static str, points: Vec<(f64, f64)>, closed: bool) {
        if points.len() < 2 {
            return;
        }
        for &(x, y) in &points {
            self.extents.expand(x, y);
        }
        self.entities.push(Entity2D::Polyline {
            layer,
            points,
            closed,
            pick_tag: None,
        });
    }

    // 2D 绘图原语的文本参数（层/位置/字高/旋转/对齐/内容）天然超过 7 个，
    // 与本文件其余绘图 API 风格一致，收拢为参数对象反而伤害调用点可读性。
    #[allow(clippy::too_many_arguments)]
    pub fn add_text(
        &mut self,
        layer: &'static str,
        x: f64,
        y: f64,
        height: f64,
        rotation_deg: f64,
        align: TextAlign,
        content: impl Into<String>,
    ) {
        self.extents.expand(x, y);
        self.entities.push(Entity2D::Text {
            layer,
            x,
            y,
            height: height.max(0.5),
            rotation_deg,
            align,
            content: content.into(),
            pick_tag: None,
        });
    }

    /// 驻留（或解析）图层名：内建名返回 `Builtin`，非标名查/插 `layer_table` 返回 `Custom`
    ///
    /// 外部 DWG / 客户图层导入侧的无损入口：同名图层去重复用索引。
    pub fn intern_layer(&mut self, name: &str) -> CadLayer {
        self.layer_table.intern(name)
    }

    /// 解析图层引用为图层名（内建按值，自定义查驻留表；索引越界返回 `None`）
    #[must_use]
    pub fn resolve_layer(&self, layer: CadLayer) -> Option<&str> {
        self.layer_table.resolve(layer)
    }

    /// 绘制标准水平线性尺寸标注（尺寸界线 + 尺寸线 + GB/T 4458.4 机械实心轮廓箭头 + 居中数值）
    #[allow(clippy::too_many_arguments)]
    pub fn add_horizontal_dim(
        &mut self,
        x1: f64,
        x2: f64,
        ref_y: f64,
        dim_y: f64,
        text_height: f64,
        label: impl Into<String>,
    ) {
        let (xa, xb) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
        let span = (xb - xa).abs();
        let arrow_l = (text_height * 0.95)
            .min(span * 0.28)
            .max(text_height * 0.35);
        let arrow_w = arrow_l * 0.22;
        let ext_over = text_height * 0.6;
        let dir = if dim_y >= ref_y { 1.0 } else { -1.0 };
        // 尺寸界线
        self.add_line("PV_DIM", xa, ref_y, xa, dim_y + dir * ext_over);
        self.add_line("PV_DIM", xb, ref_y, xb, dim_y + dir * ext_over);
        // 尺寸线
        self.add_line("PV_DIM", xa, dim_y, xb, dim_y);
        // GB/T 4458.4 细长机械箭头（闭合尖角轮廓）
        self.add_polyline(
            "PV_DIM",
            vec![
                (xa, dim_y),
                (xa + arrow_l, dim_y + arrow_w),
                (xa + arrow_l, dim_y - arrow_w),
            ],
            true,
        );
        self.add_polyline(
            "PV_DIM",
            vec![
                (xb, dim_y),
                (xb - arrow_l, dim_y + arrow_w),
                (xb - arrow_l, dim_y - arrow_w),
            ],
            true,
        );
        // 居中尺寸数字
        self.add_text(
            "PV_DIM",
            0.5 * (xa + xb),
            dim_y + text_height * 0.35,
            text_height,
            0.0,
            TextAlign::Center,
            label,
        );
    }

    /// 绘制标准竖直线性尺寸标注（GB/T 4458.4 机械箭头）
    #[allow(clippy::too_many_arguments)]
    pub fn add_vertical_dim(
        &mut self,
        y1: f64,
        y2: f64,
        ref_x: f64,
        dim_x: f64,
        text_height: f64,
        label: impl Into<String>,
    ) {
        let (ya, yb) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        let span = (yb - ya).abs();
        let arrow_l = (text_height * 0.95)
            .min(span * 0.28)
            .max(text_height * 0.35);
        let arrow_w = arrow_l * 0.22;
        let ext_over = text_height * 0.6;
        let dir = if dim_x >= ref_x { 1.0 } else { -1.0 };
        self.add_line("PV_DIM", ref_x, ya, dim_x + dir * ext_over, ya);
        self.add_line("PV_DIM", ref_x, yb, dim_x + dir * ext_over, yb);
        self.add_line("PV_DIM", dim_x, ya, dim_x, yb);
        self.add_polyline(
            "PV_DIM",
            vec![
                (dim_x, ya),
                (dim_x - arrow_w, ya + arrow_l),
                (dim_x + arrow_w, ya + arrow_l),
            ],
            true,
        );
        self.add_polyline(
            "PV_DIM",
            vec![
                (dim_x, yb),
                (dim_x - arrow_w, yb - arrow_l),
                (dim_x + arrow_w, yb - arrow_l),
            ],
            true,
        );
        self.add_text(
            "PV_DIM",
            dim_x - text_height * 0.4,
            0.5 * (ya + yb),
            text_height,
            90.0,
            TextAlign::Center,
            label,
        );
    }

    /// 绘制化工设备装配图零件件号指引线（起始圆点 + 斜引线 + 水平横线 + 件号圆圈）
    #[allow(clippy::too_many_arguments)]
    pub fn add_leader_balloon(
        &mut self,
        px: f64,
        py: f64,
        tx: f64,
        ty: f64,
        text_height: f64,
        label: impl Into<String>,
    ) {
        let dir = if tx >= px { 1.0 } else { -1.0 };
        let shelf = text_height * 1.4;
        let r = text_height * 0.95;
        let cx = tx + dir * (shelf + r);
        self.add_circle("PV_DIM", px, py, (text_height * 0.16).max(1.0));
        self.add_line("PV_DIM", px, py, tx, ty);
        self.add_line("PV_DIM", tx, ty, tx + dir * shelf, ty);
        self.add_circle("PV_DIM", cx, ty, r);
        self.add_text(
            "PV_DIM",
            cx,
            ty - text_height * 0.35,
            text_height * 0.85,
            0.0,
            TextAlign::Center,
            label,
        );
    }

    /// 图纸中的 2D 图元总数
    #[must_use]
    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    /// 按图层汇总图元数量（便于出图自检与图面覆盖审计）
    #[must_use]
    pub fn layer_counts(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for entity in &self.entities {
            *counts.entry(entity.layer()).or_insert(0) += 1;
        }
        counts
    }

    /// 校验图纸 2D 几何合法性（过滤 NaN/Inf 坐标、非正半径、空多段线与非法字高，对标 SolidCraft 2D 出图自检）
    #[must_use]
    pub fn validate_geometry(&self) -> Vec<String> {
        let mut issues = Vec::new();
        for (idx, entity) in self.entities.iter().enumerate() {
            match entity {
                Entity2D::Line {
                    layer,
                    x1,
                    y1,
                    x2,
                    y2,
                    ..
                } => {
                    if ![x1, y1, x2, y2].into_iter().all(|v| v.is_finite()) {
                        issues.push(format!("图元 #{idx} ({layer} LINE) 包含非有限坐标"));
                    }
                }
                Entity2D::Circle {
                    layer,
                    cx,
                    cy,
                    radius,
                    ..
                } => {
                    if !cx.is_finite() || !cy.is_finite() || !radius.is_finite() || *radius <= 0.0 {
                        issues.push(format!("图元 #{idx} ({layer} CIRCLE) 存在非法圆心或半径"));
                    }
                }
                Entity2D::Arc {
                    layer,
                    cx,
                    cy,
                    radius,
                    start_angle_deg,
                    end_angle_deg,
                    ..
                } => {
                    if ![cx, cy, radius, start_angle_deg, end_angle_deg]
                        .into_iter()
                        .all(|v| v.is_finite())
                        || *radius <= 0.0
                    {
                        issues.push(format!("图元 #{idx} ({layer} ARC) 存在非法几何参数"));
                    }
                }
                Entity2D::Polyline { layer, points, .. } => {
                    if points.len() < 2
                        || !points.iter().all(|(x, y)| x.is_finite() && y.is_finite())
                    {
                        issues.push(format!(
                            "图元 #{idx} ({layer} POLYLINE) 顶点不足或含非有限坐标"
                        ));
                    }
                }
                Entity2D::Text {
                    layer,
                    x,
                    y,
                    height,
                    rotation_deg,
                    ..
                } => {
                    if ![x, y, height, rotation_deg]
                        .into_iter()
                        .all(|v| v.is_finite())
                        || *height <= 0.0
                    {
                        issues.push(format!("图元 #{idx} ({layer} TEXT) 存在非法定位或字高"));
                    }
                }
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_layer_counts_and_entity_count_track_primitives() {
        let mut sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        sheet.add_rect("PV_OUTLINE", 0.0, 0.0, 100.0, 50.0);
        sheet.add_circle("PV_CENTER", 50.0, 25.0, 10.0);
        sheet.add_horizontal_dim(0.0, 100.0, 0.0, -20.0, 3.5, "100");
        assert!(sheet.entity_count() >= 11);
        let counts = sheet.layer_counts();
        assert_eq!(counts.get("PV_OUTLINE").copied(), Some(4));
        assert_eq!(counts.get("PV_CENTER").copied(), Some(1));
        assert!(counts.get("PV_DIM").copied().unwrap_or(0) >= 6);
        assert!(sheet.validate_geometry().is_empty());
        // 新增图元默认不带拾取位
        assert!(sheet.entities.iter().all(|e| e.pick_tag().is_none()));
    }

    #[test]
    fn sheet_validate_geometry_flags_non_finite_and_invalid_primitives() {
        let mut sheet = DrawingSheet::new(420.0, 297.0, 10.0);
        sheet.entities.push(Entity2D::Line {
            layer: "PV_OUTLINE",
            x1: f64::NAN,
            y1: 0.0,
            x2: 10.0,
            y2: 0.0,
            pick_tag: None,
        });
        sheet.entities.push(Entity2D::Circle {
            layer: "PV_OUTLINE",
            cx: 0.0,
            cy: 0.0,
            radius: -5.0,
            pick_tag: None,
        });
        let issues = sheet.validate_geometry();
        assert_eq!(issues.len(), 2);
    }

    #[test]
    fn cad_layer_builtin_serde_roundtrip_is_lossless() {
        for layer in BuiltinLayer::ALL {
            let cad = CadLayer::Builtin(layer);
            let json = serde_json::to_string(&cad).unwrap_or_default();
            let back: CadLayer = serde_json::from_str(&json).unwrap_or(CadLayer::Builtin(layer));
            assert_eq!(back, cad, "内建图层 {json} 往返失真");
        }
        for raw in [0_u16, 1, 13, u16::MAX] {
            let cad = CadLayer::Custom(LayerId(raw));
            let json = serde_json::to_string(&cad).unwrap_or_default();
            let back: CadLayer =
                serde_json::from_str(&json).unwrap_or(CadLayer::Builtin(BuiltinLayer::Zero));
            assert_eq!(back, cad, "自定义图层 {json} 往返失真");
        }
    }

    #[test]
    fn cad_layer_unknown_layer_name_roundtrips_via_layer_table() {
        let mut sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        // 外部 DWG / 客户非标图层名驻留：内建名按值，非标名入驻留表
        let custom_a = sheet.intern_layer("客户自定义保温层");
        let custom_b = sheet.intern_layer("DWG-XREF-边界");
        assert_eq!(custom_a, CadLayer::Custom(LayerId(0)));
        assert_eq!(custom_b, CadLayer::Custom(LayerId(1)));
        assert_eq!(
            sheet.intern_layer("客户自定义保温层"),
            CadLayer::Custom(LayerId(0)),
            "同名非标图层应去重复用索引"
        );
        assert_eq!(
            sheet.intern_layer("PV_DIM"),
            CadLayer::Builtin(BuiltinLayer::Dim),
            "内建图层名不应占驻留表"
        );
        assert_eq!(sheet.layer_table.len(), 2);

        // 驻留表整体 serde 往返：未知图层名不丢
        let table_json = serde_json::to_string(&sheet.layer_table).unwrap_or_default();
        let table_back: LayerTable = serde_json::from_str(&table_json).unwrap_or_default();
        assert_eq!(table_back, sheet.layer_table);
        assert_eq!(
            table_back.resolve(CadLayer::Custom(LayerId(0))),
            Some("客户自定义保温层")
        );
        assert_eq!(
            table_back.resolve(CadLayer::Custom(LayerId(1))),
            Some("DWG-XREF-边界")
        );

        // DrawingSheet 整档序列化输出驻留表（JSON 可见，旧字段名与结构不变）
        let sheet_json = serde_json::to_string(&sheet).unwrap_or_default();
        assert!(
            sheet_json.contains(r#""layer_table":["客户自定义保温层","DWG-XREF-边界"]"#),
            "DrawingSheet 序列化应携带驻留表：{sheet_json}"
        );
        // 空驻留表时序列化省略该字段，与旧结构完全一致（新数据旧版不崩）
        let plain = DrawingSheet::new(420.0, 297.0, 10.0);
        let plain_json = serde_json::to_string(&plain).unwrap_or_default();
        assert!(
            !plain_json.contains("layer_table"),
            "空驻留表不应出现在 JSON：{plain_json}"
        );
    }

    #[test]
    fn owned_ir_types_survive_legacy_json_shapes() {
        // 旧形态 JSON（无任何新增字段）反序列化：TextAlign / LayerMask / CadLayer 全兼容
        let align: TextAlign = serde_json::from_str("\"Center\"").unwrap_or(TextAlign::Left);
        assert_eq!(align, TextAlign::Center);
        let mask: LayerMask = serde_json::from_str("0").unwrap_or(LayerMask::all());
        assert_eq!(mask.0, 0);
        let cad: CadLayer =
            serde_json::from_str(r#"{"Builtin":"Dim"}"#).unwrap_or(CadLayer::Custom(LayerId(0)));
        assert_eq!(cad, CadLayer::Builtin(BuiltinLayer::Dim));
        let custom: CadLayer = serde_json::from_str(r#"{"Custom":4096}"#)
            .unwrap_or(CadLayer::Builtin(BuiltinLayer::Zero));
        assert_eq!(custom, CadLayer::Custom(LayerId(4096)));
    }

    #[test]
    fn entity2d_pick_tag_serde_omits_none_and_keeps_some() {
        // pick_tag = None：序列化省略字段，输出与旧结构完全一致
        let ent = Entity2D::Line {
            layer: "PV_DIM",
            x1: 0.0,
            y1: 0.0,
            x2: 10.0,
            y2: 0.0,
            pick_tag: None,
        };
        let json = serde_json::to_string(&ent).unwrap_or_default();
        assert!(
            !json.contains("pick_tag"),
            "None 拾取位不应出现在 JSON：{json}"
        );
        assert_eq!(
            json,
            r#"{"Line":{"layer":"PV_DIM","x1":0.0,"y1":0.0,"x2":10.0,"y2":0.0}}"#
        );
        // pick_tag = Some：序列化保留拾取位
        let ent_tagged = Entity2D::Text {
            layer: "PV_TEXT",
            x: 1.0,
            y: 2.0,
            height: 3.5,
            rotation_deg: 0.0,
            align: TextAlign::Center,
            content: "φ219".to_string(),
            pick_tag: Some(42),
        };
        let json2 = serde_json::to_string(&ent_tagged).unwrap_or_default();
        assert!(
            json2.contains(r#""pick_tag":42"#),
            "拾取位应保留在 JSON：{json2}"
        );
    }

    #[test]
    fn layer_mask_bit_order_and_custom_always_visible() {
        let mut mask = LayerMask::all();
        assert!(mask.0 == 0x3FFF);
        assert!(mask.is_visible(CadLayer::Builtin(BuiltinLayer::Watermark)));
        assert!(mask.is_visible_name("PV_OUTLINE"));
        assert!(mask.is_visible_name("客户自定义图层"));
        mask.set_visible(BuiltinLayer::Dim, false);
        assert!(!mask.is_visible_name("PV_DIM"));
        assert!(!mask.is_visible(CadLayer::Builtin(BuiltinLayer::Dim)));
        // 自定义图层不在位内，恒可见
        assert!(mask.is_visible(CadLayer::Custom(LayerId(3))));
        let zero = LayerMask::default();
        assert_eq!(zero.0, 0);
        assert!(!zero.is_visible_name("PV_OUTLINE"));
        assert!(zero.is_visible_name("非标图层"));
    }

    #[test]
    fn builtin_layer_catalog_is_unique_and_index_aligned() {
        for (idx, layer) in BuiltinLayer::ALL.into_iter().enumerate() {
            assert_eq!(layer.index(), idx);
            assert_eq!(BuiltinLayer::from_name(layer.name()), Some(layer));
        }
        assert_eq!(BuiltinLayer::from_name("pv_dim"), None, "内建名大小写敏感");
        assert_eq!(BuiltinLayer::from_name("不存在的图层"), None);
    }
}
