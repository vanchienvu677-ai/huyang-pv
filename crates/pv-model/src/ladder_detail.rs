//! 梯子三维几何增强细部规格（自 specs.rs 拆出，签名与语义零变更）
//!
//! 持久化于文档侧表 `__ladder.{node_id}`，兼容立/卧/变径直梯与储罐盘梯；
//! 经 `specs.rs` 顶部 `pub use` 再导出，外部 `pv_model::LadderDetailSpec` 路径不变。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 梯子三维几何增强细部规格（持久化于文档侧表 `__ladder.{node_id}`，兼容立/卧/变径直梯与储罐盘梯）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct LadderDetailSpec {
    /// 是否为卧式容器独立直梯（GHPV `3270`，沿世界竖直方向/+X_local 爬升）
    #[serde(default)]
    pub is_horizontal_vessel: bool,
    /// 卧式直梯沿容器轴向位置 Xp（mm，相对父主构件起点）
    #[serde(default)]
    pub horiz_z_mm: f64,
    /// 卧式直梯横向侧偏位置 Yp（mm，相对容器中心轴）
    #[serde(default)]
    pub horiz_y_mm: f64,
    /// 卧式直梯朝向标识（`1` = 正向背离筒体，`-1` = 反向）
    #[serde(default)]
    pub horiz_dir: i32,
    /// 起爬端所在壳体外径半径（mm，`<= 0` 时沿用父构件半径；用于跨变径段/锥壳直梯）
    #[serde(default)]
    pub start_shell_radius_mm: f64,
    /// 终爬端所在壳体外径半径（mm，`<= 0` 时同起爬端半径）
    #[serde(default)]
    pub end_shell_radius_mm: f64,
    /// 储罐盘梯终点方位角（度，仅 `has_custom_end_angle=true` 时生效）
    #[serde(default)]
    pub end_angle_deg: f64,
    /// 是否显式指定盘梯终点方位角（高惠 `3401` `stairEndAngle`）
    #[serde(default)]
    pub has_custom_end_angle: bool,
    /// 盘梯旋向是否为逆时针上升（`false`=顺时针，`true`=逆时针）
    #[serde(default)]
    pub ccw_spiral: bool,
    /// 盘梯坡度角或附加跨度提示（度 / mm）
    #[serde(default)]
    pub slope_or_span_hint: f64,
}

impl LadderDetailSpec {
    /// 判断细部配置是否全为默认值
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.is_horizontal_vessel
            && self.horiz_z_mm.abs() <= 1e-4
            && self.horiz_y_mm.abs() <= 1e-4
            && self.horiz_dir == 0
            && self.start_shell_radius_mm <= 0.0
            && self.end_shell_radius_mm <= 0.0
            && !self.has_custom_end_angle
            && !self.ccw_spiral
            && self.slope_or_span_hint.abs() <= 1e-4
    }
}
