//! ISO 10303-21 STEP AP214 导出子模块

pub mod analytic_brep;
pub mod assembly;
pub mod backend;
pub mod encoding;
mod fast_fmt;
pub mod mesh_clean;
#[cfg(feature = "solidcore-brep")]
pub mod solidcore_brep;
pub mod writer;

use crate::dto::{ExportReport, ExportTechSummary};
use crate::error::ExportError;
#[cfg(feature = "solidcore-brep")]
use backend::SolidcoreBrepBackend;
use backend::{BuiltinStepBackend, StepGeometryBackend};
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// STEP 导出万管与精简策略模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum StepExportMode {
    /// 配管提资精简模式（跳过内部换热管束与折流板，体积 < 2MB，专供 PDMS/E3D/SP3D 提资）
    PipingSimplified,
    /// 装配引用复用模式（默认：相同规格换热管仅写 1 份原型几何，通过 NAUO+变换矩阵复用）
    #[default]
    AssemblyInstanced,
    /// 全量展开模式（逐根展开，超 2000 根自动告警截断防溢爆）
    FullExpanded,
}

/// STEP 导出坐标系向上轴方向（适配不同下游 CAD/配管软件习惯）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum StepUpAxis {
    /// Z 轴向上（PDMS / E3D / AutoCAD / 化工配管默认）
    #[default]
    ZUp,
    /// Y 轴向上（SolidWorks / Inventor / WebGL 默认，自动施加绕 X 轴 -90° 装配变换）
    YUp,
}

/// STEP AP214 导出配置项
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepExportOptions {
    /// 导出模式（默认 `AssemblyInstanced`）
    pub mode: StepExportMode,
    /// 主构件优先使用解析回转体精确 B-Rep（默认 `true`）
    pub prefer_analytic_brep: bool,
    /// 是否使用车间制造报工配色（完工构件翠绿色）
    pub use_workshop_colors: bool,
    /// 网格兜底顶点焊接容差（mm，默认 `1e-4`）
    pub mesh_weld_tolerance_mm: f64,
    /// 导出坐标系向上轴方向（默认 Z 轴向上）
    #[serde(default)]
    pub up_axis: StepUpAxis,
    /// 仅导出主体承压主构件（跳过全部附属件，极速提资用）
    #[serde(default)]
    pub main_components_only: bool,
    /// 省略垫片等密封件细节
    #[serde(default)]
    pub hide_bolts_gaskets: bool,
    /// 省略内部件（换热管束、塔盘、填料、防冲板、搅拌器、牺牲阳极）
    #[serde(default)]
    pub hide_internals: bool,
    /// 启用 SolidCore 纯 Rust B-Rep 布尔内核（真开孔相贯裁剪 + AP242 输出，需启用 `solidcore-brep` feature）
    #[serde(default)]
    pub use_solidcore_brep: bool,
}

impl Default for StepExportOptions {
    fn default() -> Self {
        Self {
            mode: StepExportMode::AssemblyInstanced,
            prefer_analytic_brep: true,
            use_workshop_colors: false,
            mesh_weld_tolerance_mm: 1e-4,
            up_axis: StepUpAxis::ZUp,
            main_components_only: false,
            hide_bolts_gaskets: false,
            hide_internals: false,
            use_solidcore_brep: false,
        }
    }
}

/// 内存导出 STEP 字符串及统计报告（自动按 `options.use_solidcore_brep` 与编译特性调度后端）
pub fn export_step_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<(String, ExportReport), ExportError> {
    let (content, stats, warnings, format_label) = if options.use_solidcore_brep {
        #[cfg(feature = "solidcore-brep")]
        {
            let (c, s, w) = SolidcoreBrepBackend.export_step(doc, scene, tech, options)?;
            (c, s, w, "STEP AP242 (SolidCore B-Rep)")
        }
        #[cfg(not(feature = "solidcore-brep"))]
        {
            let (c, s, mut w) = BuiltinStepBackend.export_step(doc, scene, tech, options)?;
            w.insert(
                0,
                "当前构建未启用 solidcore-brep 特性，已自动回退至内置解析 STEP AP214 后端"
                    .to_string(),
            );
            (c, s, w, "STEP AP214")
        }
    } else {
        let (c, s, w) = BuiltinStepBackend.export_step(doc, scene, tech, options)?;
        (c, s, w, "STEP AP214")
    };
    let _ = warnings.is_empty();
    let report = ExportReport {
        format: format_label.to_string(),
        output_path: None,
        stats,
        warnings,
    };
    Ok((content, report))
}

/// 导出 STEP AP214 文件至指定路径
pub fn export_step_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<ExportReport, ExportError> {
    let path_ref = path.as_ref();
    // 内置 AP214 后端直接流式写出至缓冲文件，省去大体积 STEP 正文的整块二次内存拷贝
    let use_stream_builtin = !options.use_solidcore_brep || !cfg!(feature = "solidcore-brep");
    if use_stream_builtin {
        let (writer, file_title, mut stats, mut warnings) =
            assembly::build_step_assembly_writer(doc, scene, tech, options)?;
        if options.use_solidcore_brep {
            warnings.insert(
                0,
                "当前构建未启用 solidcore-brep 特性，已自动回退至内置解析 STEP AP214 后端"
                    .to_string(),
            );
        }
        if let Some(parent) = path_ref.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| ExportError::Io(format!("创建导出目录失败: {e}")))?;
        }
        let file = std::fs::File::create(path_ref)
            .map_err(|e| ExportError::Io(format!("创建 STEP 文件失败: {e}")))?;
        let mut buf_writer = std::io::BufWriter::with_capacity(256 * 1024, file);
        let written = writer
            .write_to_writer(
                &mut buf_writer,
                &file_title,
                "PVStudio",
                &doc.meta.company_name,
            )
            .map_err(|e| ExportError::Io(format!("写入 STEP 文件失败: {e}")))?;
        std::io::Write::flush(&mut buf_writer)
            .map_err(|e| ExportError::Io(format!("刷新 STEP 文件缓冲失败: {e}")))?;
        stats.byte_len = written;
        return Ok(ExportReport {
            format: "STEP AP214".to_string(),
            output_path: Some(path_ref.display().to_string()),
            stats,
            warnings,
        });
    }

    let (content, mut report) = export_step_to_string(doc, scene, tech, options)?;
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建导出目录失败: {e}")))?;
    }
    std::fs::write(path_ref, content.as_bytes())
        .map_err(|e| ExportError::Io(format!("写入 STEP 文件失败: {e}")))?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets;

    #[test]
    fn step_piping_simplified_stays_under_2mb_and_skips_tubes() -> Result<(), ExportError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let opts = StepExportOptions {
            mode: StepExportMode::PipingSimplified,
            ..Default::default()
        };
        let (step, report) = export_step_to_string(&doc, &scene, None, &opts)?;
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.trim_end().ends_with("END-ISO-10303-21;"));
        assert!(step.contains("AUTOMOTIVE_DESIGN"));
        assert_eq!(report.stats.instanced_tube_count, 0);
        assert!(
            report.stats.byte_len < 2 * 1024 * 1024,
            "PipingSimplified 体积超出 2MB 限制: {} bytes ({} entities)",
            report.stats.byte_len,
            report.stats.entity_count
        );
        Ok(())
    }

    #[test]
    fn step_assembly_instanced_reuses_single_tube_prototype_on_3e_128() -> Result<(), ExportError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let opts = StepExportOptions {
            mode: StepExportMode::AssemblyInstanced,
            ..Default::default()
        };
        let (step, report) = export_step_to_string(&doc, &scene, None, &opts)?;
        assert_eq!(report.stats.tube_prototype_count, 1);
        assert!(report.stats.instanced_tube_count >= 400);
        assert!(step.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE"));
        assert!(step.contains("ITEM_DEFINED_TRANSFORMATION"));
        Ok(())
    }

    #[test]
    fn step_v1101_embeds_chinese_x2_property_tree_and_elliptical_nurbs() -> Result<(), ExportError>
    {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let (step, _) = export_step_to_string(&doc, &scene, None, &StepExportOptions::default())?;
        assert!(step.contains("\\X2\\"));
        assert!(step.contains("DESCRIPTIVE_REPRESENTATION_ITEM"));
        assert!(step.contains("SURFACE_OF_REVOLUTION"));
        assert!(step.contains("RATIONAL_B_SPLINE_CURVE"));
        Ok(())
    }
}
