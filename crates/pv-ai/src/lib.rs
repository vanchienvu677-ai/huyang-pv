#![recursion_limit = "512"]
// 与 pv-engine 同口径：历史 JSON 装配处双层 if 结构保留（clippy collapsible_if）
#![allow(clippy::collapsible_if)]

//! L5 无头 AI 部门（解耦五第 2 条）：AI 建模闭环全部计算逻辑自 `pv-engine`
//! 下沉至此，桌面端 `egui` 面板与无头 CLI/Server 共用同一实现。
//!
//! 模块划分：
//! - [`planner`]：DesignSpec 规划（自然语言/CSV 两区协议）、底模匹配继承、
//!   批量建机（设备一览表/多 Sheet/多文件）；对 L4 仅输出 [`pv_engine::EngineCommand`]；
//! - [`runtime`]：大模型对话/ACP 代理协议层与统一 AI 工具面（`ai_tools`）。
//!
//! 依赖纪律：仅依赖 L4 `pv-engine`（命令执行/自检执行路径）及更低层无头
//! crate，严禁引入 `egui`/`wgpu` 等桌面 GUI/GPU 依赖（`xtask layers` 无头
//! 纯净性门禁强制）。

pub mod planner;
pub mod runtime;

pub use planner::{
    Planner, PlannerError, PlannerInput, TemplatePlanner,
    batch_build::{BatchBuildReport, BatchSpecEntry},
};
