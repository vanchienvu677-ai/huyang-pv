//! 3D 制造可达性与规范间距体检报告数据结构与 Markdown 渲染

use pv_model::NodeId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// 体检告警严重级别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AccessibilitySeverity {
    /// 阻断级缺陷（实体干涉、焊缝直接切割、超规范红线、吊点低于重心）
    Error,
    /// 工艺预警（操作净空不足、补强圈跨焊缝需附加探伤、吊索倾角偏大）
    Warning,
}

impl AccessibilitySeverity {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Error => "阻断",
            Self::Warning => "预警",
        }
    }
}

/// 体检项分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AccessibilityCategory {
    /// ① 环/纵焊缝与开孔/补强圈最小净距
    WeldClearance,
    /// ② 法兰螺柱扳手操作空间
    WrenchClearance,
    /// ③ 人孔旋转开盖包络干涉
    ManholeSwingEnvelope,
    /// ④ 吊耳起吊钢丝绳包角与底口避让及稳定性
    LiftingSlingClearance,
}

impl AccessibilityCategory {
    /// 中文分类名
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::WeldClearance => "焊缝与开孔/补强圈净距",
            Self::WrenchClearance => "法兰螺柱扳手空间",
            Self::ManholeSwingEnvelope => "人孔开盖旋转包络",
            Self::LiftingSlingClearance => "吊耳钢丝绳包角与避让",
        }
    }
}

/// 单条制造可达性与规范间距体检发现
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AccessibilityFinding {
    pub category: AccessibilityCategory,
    pub severity: AccessibilitySeverity,
    /// 主要涉事构件节点 ID
    pub primary_node_id: NodeId,
    /// 关联/碰撞对手构件节点 ID 列表（如母壳体、相邻接管、梯子、平台、支座）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_node_ids: Vec<NodeId>,
    /// 主构件名称/位号
    pub component_tag: String,
    /// 问题标题
    pub title: String,
    /// 实测净距（mm；角度类检查记为角度值；负值表示穿透/干涉深度）
    pub measured_clearance_mm: f64,
    /// 规范/工艺要求最小净距（mm；角度类为上限）
    pub required_clearance_mm: f64,
    /// 引用规范条款
    pub standard_clause: String,
    /// 量化整改建议
    pub remediation: String,
}

/// 整台设备 3D 制造可达性与规范间距体检报告
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MfgAccessibilityReport {
    pub equipment_tag: String,
    pub checked_openings: usize,
    pub checked_flanges: usize,
    pub checked_manholes: usize,
    pub checked_lifting_lugs: usize,
    pub findings: Vec<AccessibilityFinding>,
    pub error_count: usize,
    pub warning_count: usize,
    /// 是否无阻断级错误（`error_count == 0`）
    pub passed: bool,
}

impl MfgAccessibilityReport {
    /// 是否完全合规零告警（既无 Error 也无 Warning）
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    /// 渲染简洁 Markdown 体检汇总表
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::with_capacity(1024);
        let _ = writeln!(
            out,
            "## 3D 制造可达性与规范间距体检 — {}\n",
            self.equipment_tag
        );
        let _ = writeln!(
            out,
            "- 已检对象：开孔 {} 个 / 法兰 {} 个 / 人孔(快开) {} 个 / 吊耳组 {} 组",
            self.checked_openings,
            self.checked_flanges,
            self.checked_manholes,
            self.checked_lifting_lugs
        );
        let _ = writeln!(
            out,
            "- 结论：{}（阻断 {} 项，预警 {} 项）\n",
            if self.passed {
                "通过（无阻断干涉）"
            } else {
                "不通过（存在阻断干涉）"
            },
            self.error_count,
            self.warning_count
        );
        if !self.findings.is_empty() {
            out.push_str("| 级别 | 类别 | 位号 | 问题 | 实测值 | 限值 | 规范条款 | 整改建议 |\n");
            out.push_str("|---|---|---|---|---:|---:|---|---|\n");
            for f in &self.findings {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {:.1} | {:.1} | {} | {} |",
                    f.severity.label(),
                    f.category.label(),
                    f.component_tag,
                    f.title,
                    f.measured_clearance_mm,
                    f.required_clearance_mm,
                    f.standard_clause,
                    f.remediation
                );
            }
        }
        out
    }
}
