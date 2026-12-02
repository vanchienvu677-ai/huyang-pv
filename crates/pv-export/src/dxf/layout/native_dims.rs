//! 原生 DWG 尺寸标注语义中间表示（图纸 2D 图元 → `acadrust` 原生 `DIMENSION` 实体桥）
//!
//! `DrawingSheet` 图元层不携带标注语义（保持 L0 `pv-geom::drafting` 纯净），
//! 本模块在 2D 布局层登记「线性 / 直径 / 半径 / 角度」四类标注的定义点与
//! 真实毫米文本，供 `crate::dwg` 直出原生可编辑 `DIMENSION` 实体。

/// 原生尺寸标注语义（坐标均为模型空间毫米；图纸空间 1:1 模式由写出端统一变换）
#[derive(Debug, Clone, PartialEq)]
pub enum NativeDimensionSpec {
    /// 线性尺寸（水平 / 竖直 / 旋转）
    Linear {
        /// 第一尺寸界线原点
        p1: [f64; 2],
        /// 第二尺寸界线原点
        p2: [f64; 2],
        /// 尺寸线通过点（决定标注偏移位置）
        line_point: [f64; 2],
        /// 尺寸线旋转角（度；0 = 水平，90 = 竖直）
        rotation_deg: f64,
        /// 真实毫米标注文本（如 `12000` / `Φ2400`）
        text: String,
    },
    /// 直径尺寸（Φ，指向圆周弦点）
    Diameter {
        /// 圆心
        center: [f64; 2],
        /// 圆周上弦点（尺寸线穿过）
        chord_point: [f64; 2],
        /// 真实毫米标注文本
        text: String,
    },
    /// 半径尺寸（R）
    Radius {
        /// 圆心
        center: [f64; 2],
        /// 圆周拾取点
        point: [f64; 2],
        /// 真实毫米标注文本
        text: String,
    },
    /// 角度尺寸（两线夹角）
    Angular {
        /// 第一条线 `(起点, 终点)`
        line1: [[f64; 2]; 2],
        /// 第二条线 `(起点, 终点)`
        line2: [[f64; 2]; 2],
        /// 尺寸弧线通过点
        arc_point: [f64; 2],
        /// 角度标注文本（如 `120°`）
        text: String,
    },
}

impl NativeDimensionSpec {
    /// 标注覆盖文本（真实毫米值，原生 DWG 中仍可编辑）
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Linear { text, .. }
            | Self::Diameter { text, .. }
            | Self::Radius { text, .. }
            | Self::Angular { text, .. } => text,
        }
    }

    /// 对标注全部定义点坐标应用同一仿射映射（尺寸线通过点/弧线通过点/线段端点一并变换）
    ///
    /// 图纸空间 1:1 模式下以 `f = 1/scale` 调用，使标注与缩放后几何严格对齐；
    /// 覆写文本为真实毫米值，保持 DIMLFAC 测量比例还原口径不变。
    pub fn map_points(&mut self, f: impl Fn([f64; 2]) -> [f64; 2]) {
        match self {
            Self::Linear {
                p1, p2, line_point, ..
            } => {
                *p1 = f(*p1);
                *p2 = f(*p2);
                *line_point = f(*line_point);
            }
            Self::Diameter {
                center,
                chord_point,
                ..
            } => {
                *center = f(*center);
                *chord_point = f(*chord_point);
            }
            Self::Radius { center, point, .. } => {
                *center = f(*center);
                *point = f(*point);
            }
            Self::Angular {
                line1,
                line2,
                arc_point,
                ..
            } => {
                for p in line1.iter_mut().chain(line2.iter_mut()) {
                    *p = f(*p);
                }
                *arc_point = f(*arc_point);
            }
        }
    }
}
