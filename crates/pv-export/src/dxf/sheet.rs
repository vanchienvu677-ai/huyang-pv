//! 2D 矢量工程图纸中间表示（`DrawingSheet` IR）
//!
//! 为 AC1009 DXF 写出及未来桌面端所见即所得 2D 预览 / PDF 导出提供统一矢量原语层。

/// 2D 轴对齐包围盒（mm）
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// 左对齐
    #[default]
    Left,
    /// 水平居中
    Center,
    /// 右对齐
    Right,
}

/// 2D 矢量图元原语（严格对应 AutoCAD R12 支持的原生实体）
#[derive(Debug, Clone, PartialEq)]
pub enum Entity2D {
    /// 直线段（`LINE`）
    Line {
        layer: &'static str,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    /// 整圆（`CIRCLE`）
    Circle {
        layer: &'static str,
        cx: f64,
        cy: f64,
        radius: f64,
    },
    /// 圆弧（`ARC`，起止角为度，逆时针）
    Arc {
        layer: &'static str,
        cx: f64,
        cy: f64,
        radius: f64,
        start_angle_deg: f64,
        end_angle_deg: f64,
    },
    /// 多段线（`POLYLINE` + `VERTEX` + `SEQEND`，R12 100% 兼容）
    Polyline {
        layer: &'static str,
        points: Vec<(f64, f64)>,
        closed: bool,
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
    },
}

/// 单张 2D 工程图纸中间表示
#[derive(Debug, Clone)]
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
        });
    }

    /// 绘制标准水平线性尺寸标注（尺寸界线 + 尺寸线 + 斜线箭头 + 居中数值，R12 零样式依赖）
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
        let tick = text_height * 0.55;
        let ext_over = text_height * 0.6;
        let dir = if dim_y >= ref_y { 1.0 } else { -1.0 };
        // 尺寸界线
        self.add_line("PV_DIM", x1, ref_y, x1, dim_y + dir * ext_over);
        self.add_line("PV_DIM", x2, ref_y, x2, dim_y + dir * ext_over);
        // 尺寸线
        self.add_line("PV_DIM", x1, dim_y, x2, dim_y);
        // 45° 建筑/工程短斜线起止符
        self.add_line("PV_DIM", x1 - tick, dim_y - tick, x1 + tick, dim_y + tick);
        self.add_line("PV_DIM", x2 - tick, dim_y - tick, x2 + tick, dim_y + tick);
        // 居中尺寸数字
        self.add_text(
            "PV_DIM",
            0.5 * (x1 + x2),
            dim_y + text_height * 0.35,
            text_height,
            0.0,
            TextAlign::Center,
            label,
        );
    }

    /// 绘制标准竖直线性尺寸标注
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
        let tick = text_height * 0.55;
        let ext_over = text_height * 0.6;
        let dir = if dim_x >= ref_x { 1.0 } else { -1.0 };
        self.add_line("PV_DIM", ref_x, y1, dim_x + dir * ext_over, y1);
        self.add_line("PV_DIM", ref_x, y2, dim_x + dir * ext_over, y2);
        self.add_line("PV_DIM", dim_x, y1, dim_x, y2);
        self.add_line("PV_DIM", dim_x - tick, y1 - tick, dim_x + tick, y1 + tick);
        self.add_line("PV_DIM", dim_x - tick, y2 - tick, dim_x + tick, y2 + tick);
        self.add_text(
            "PV_DIM",
            dim_x - text_height * 0.4,
            0.5 * (y1 + y2),
            text_height,
            90.0,
            TextAlign::Center,
            label,
        );
    }
}
