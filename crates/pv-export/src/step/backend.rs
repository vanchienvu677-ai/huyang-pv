//! STEP 几何导出后端抽象（默认纯 Rust 内置轨道 + 预留 `solidcore-brep` feature 隔离桩）

use crate::dto::{ExportStats, ExportTechSummary};
use crate::error::ExportError;
use crate::step::assembly::build_step_assembly;
use crate::step::StepExportOptions;
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;

/// STEP 几何后端统一抽象
pub trait StepGeometryBackend {
    /// 将文档与求值场景序列化为 ISO 10303-21 STEP 字符串
    fn export_step(
        &self,
        doc: &PvDocument,
        scene: &EvaluatedScene,
        tech: Option<&ExportTechSummary>,
        options: &StepExportOptions,
    ) -> Result<(String, ExportStats, Vec<String>), ExportError>;
}

/// 默认纯 Rust 零 C++ 依赖 STEP AP214 后端
#[derive(Debug, Default, Clone, Copy)]
pub struct BuiltinStepBackend;

impl StepGeometryBackend for BuiltinStepBackend {
    fn export_step(
        &self,
        doc: &PvDocument,
        scene: &EvaluatedScene,
        tech: Option<&ExportTechSummary>,
        options: &StepExportOptions,
    ) -> Result<(String, ExportStats, Vec<String>), ExportError> {
        build_step_assembly(doc, scene, tech, options)
    }
}

/// 预留 `solidcore-brep` 外部内核适配桩（需通过斜接管布尔、CAD 打开与中文树三项门禁后启用）
#[cfg(feature = "solidcore-brep")]
#[derive(Debug, Default, Clone, Copy)]
pub struct SolidcoreBrepBackend;

#[cfg(feature = "solidcore-brep")]
impl StepGeometryBackend for SolidcoreBrepBackend {
    fn export_step(
        &self,
        doc: &PvDocument,
        scene: &EvaluatedScene,
        tech: Option<&ExportTechSummary>,
        options: &StepExportOptions,
    ) -> Result<(String, ExportStats, Vec<String>), ExportError> {
        // 当前回退至 BuiltinStepBackend，待 solidcore-step 实证门禁通过后接入
        BuiltinStepBackend.export_step(doc, scene, tech, options)
    }
}
