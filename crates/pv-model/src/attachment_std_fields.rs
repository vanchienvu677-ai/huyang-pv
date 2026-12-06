//! 附属件/内件/外盘管精细三维与国标选型持久化扩展（`__att_extra.{node_id}`）
//!
//! 采用 `#[serde(default)]` 向后兼容历史 `.pvdoc` 文件；全空时自动从 `ProjectMeta::extra_params` 清理。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 附属件/内件/外盘管精细三维与标准选型参数（持久化于文档侧表 `__att_extra.{node_id}`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct AttachmentExtraSpec {
    /// 盘管是否布置于容器内腔（`true`=内盘管，`false`=外贴合盘管/半管）
    #[serde(default)]
    pub coil_inside: bool,
    /// 盘管截面是否为半圆弧贴壳半管（`true`=半圆半管，`false`=完整圆管）
    #[serde(default)]
    pub coil_half_pipe: bool,
    /// 盘管中心轨迹半径 R（mm，`<= 0` 时自动贴合父壳体）
    #[serde(default)]
    pub coil_radius_mm: f64,
    /// 盘管进口方位角（度）
    #[serde(default)]
    pub coil_inlet_angle_deg: f64,
    /// 盘管出口方位角（度）
    #[serde(default)]
    pub coil_outlet_angle_deg: f64,
    /// 内部斜梯倾斜角 α（度）
    #[serde(default)]
    pub slope_deg: f64,
    /// 踏步数量 / 分程隔板数 / 螺旋头数提示
    #[serde(default)]
    pub count_hint: u32,
    /// 流道宽度 B（mm，外夹套螺旋导流板等）
    #[serde(default)]
    pub channel_width_mm: f64,
    /// 螺距或间距 p（mm）
    #[serde(default)]
    pub pitch_mm: f64,
    /// 次级曲面半径（mm，如浮头盖球冠半径 SR）
    #[serde(default)]
    pub secondary_radius_mm: f64,
    /// 次级外径（mm，如浮头法兰外径 / 夹套螺旋外径）
    #[serde(default)]
    pub secondary_od_mm: f64,
    /// 分程/结构细分代号（如 `"2"` 四管程、`"1"` 两管程、`"elbow_down"` 等）
    #[serde(default)]
    pub sub_mode: String,
    /// 卧式托架梁/支耳横向偏移（mm）
    #[serde(default)]
    pub bracket_y_mm: f64,
    /// 卧式托架梁/支耳顶面标高（mm）
    #[serde(default)]
    pub bracket_height_mm: f64,
    /// 标准型号代号（如 `"B6"`、`"SP-1-3"`、`"A4"`，解耦位号名称与标准查表绑定）
    #[serde(default)]
    pub std_model_code: String,
    /// 组焊垫板独立材质（为空时按标准或随主体材质；填写 `"Q345R"` 等则与主体形成 `Q235B/Q345R` 组合）
    #[serde(default)]
    pub pad_material: String,
    /// 保温退让/支架外伸净距（mm；B 型耳座底板退让距，或铭牌支架保温高）
    #[serde(default)]
    pub insulation_gap_mm: f64,
    /// 侧壁板式吊耳是否按封头切线骑跨布置并装配封头水平撑筋板
    #[serde(default)]
    pub mount_at_head_tangent: bool,
    /// 卸料/人孔是否配装内部防料落挡板与定位挡块
    #[serde(default)]
    pub manhole_has_baffle_plate: bool,
    /// 补强圈外缘是否生成 `M10` 信号检漏丝堵孔特征
    #[serde(default)]
    pub repad_tell_hole: bool,
    /// 螺旋盘管周向均布 U 型支撑卡子数量（0 表示不单独生成支撑卡）
    #[serde(default)]
    pub coil_support_count: u32,
    /// 保温支承圈周向分段数量（0 或 1 表示整环，>= 2 表示带搭接间隙的分段弧板）
    #[serde(default)]
    pub insulation_ring_segments: u32,
    /// 静电接地板数量覆写（0 表示按 SH/T 3097 规程自动判断；如设为 2 则生成 2 块）
    #[serde(default)]
    pub ground_lug_count: u32,
    /// 接地板独立安装高度（mm，`> 0` 时脱离铭牌固定定位单独布置）
    #[serde(default)]
    pub ground_independent_z_mm: f64,
}

impl AttachmentExtraSpec {
    /// 判断细部配置是否全为默认值
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.coil_inside
            && !self.coil_half_pipe
            && self.coil_radius_mm <= 0.0
            && self.coil_inlet_angle_deg.abs() <= 1e-4
            && self.coil_outlet_angle_deg.abs() <= 1e-4
            && self.slope_deg.abs() <= 1e-4
            && self.count_hint == 0
            && self.channel_width_mm <= 0.0
            && self.pitch_mm <= 0.0
            && self.secondary_radius_mm <= 0.0
            && self.secondary_od_mm <= 0.0
            && self.sub_mode.trim().is_empty()
            && self.bracket_y_mm.abs() <= 1e-4
            && self.bracket_height_mm.abs() <= 1e-4
            && self.std_model_code.trim().is_empty()
            && self.pad_material.trim().is_empty()
            && self.insulation_gap_mm <= 0.0
            && !self.mount_at_head_tangent
            && !self.manhole_has_baffle_plate
            && !self.repad_tell_hole
            && self.coil_support_count == 0
            && self.insulation_ring_segments == 0
            && self.ground_lug_count == 0
            && self.ground_independent_z_mm <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_spec_legacy_json_deserializes_and_roundtrips() -> Result<(), String> {
        let legacy = r#"{"coil_half_pipe":true,"coil_inlet_angle_deg":15.0}"#;
        let parsed: AttachmentExtraSpec =
            serde_json::from_str(legacy).map_err(|e| format!("反序列化失败: {e}"))?;
        if !parsed.coil_half_pipe || !parsed.std_model_code.is_empty() {
            return Err("旧 JSON 新增扩展字段应回退为默认空值".to_string());
        }
        let empty = AttachmentExtraSpec::default();
        if !empty.is_empty() {
            return Err("默认 AttachmentExtraSpec 应判定为 empty".to_string());
        }
        Ok(())
    }
}
