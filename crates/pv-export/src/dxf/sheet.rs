//! 2D 矢量工程图纸中间表示（`DrawingSheet` IR）
//!
//! 为 AC1009 DXF 写出及未来桌面端所见即所得 2D 预览 / PDF 导出提供统一矢量原语层。

use std::collections::BTreeMap;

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
        });
        sheet.entities.push(Entity2D::Circle {
            layer: "PV_OUTLINE",
            cx: 0.0,
            cy: 0.0,
            radius: -5.0,
        });
        let issues = sheet.validate_geometry();
        assert_eq!(issues.len(), 2);
    }
}
