//! L5 无头扩展部门（解耦五第 3 条）：外部扩展能力与宿主解耦的无头纯计算层。
//!
//! 模块划分：
//! - [`mcp`]：MCP 工具调用三级权限校验与 OS 命名 IPC（Unix Domain Socket /
//!   Named Pipe）端点地址抽象的纯函数构造；
//! - [`plugins`]：零 `unsafe` 外部进程插件启动参数封装（环境净化 + 平台沙箱参数）。
//!
//! 依赖纪律：零 `egui`/`wgpu` 桌面依赖（`xtask layers` 无头纯净门禁强制）；
//! 本轮仅落无头纯函数骨架与单测，`egui::Context` 唤醒闭包反转（控制桥回调域）
//! 待桌面解构（Phase 2-1）一并接入，见方案文档解耦五注记。

pub mod mcp;
pub mod plugins;
