//! L4 统一 AI/MCP 工具定义、调度与路径安全审计中心
//!
//! 同时服务：`pv-cli mcp`（无头/桌面直连 MCP）、`pv-desktop control_bridge`（桌面控制通道）
//! 及桌面端内置多轮 Tool-Calling LLM 智能体。全线零 `unsafe`/`unwrap`/`expect`/`panic!`。

mod handlers;
pub mod skill_ref;

use crate::{EngineCommand, PvEngine};
use pv_model::NodeId;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// AI 工具执行上下文
#[derive(Debug, Clone, Copy)]
pub struct AiToolContext<'a> {
    /// 允许读写的工作区根目录（`None` 时按进程当前目录）
    pub workspace_root: Option<&'a Path>,
    /// 是否允许执行涉及磁盘读写的工具（如导出 STEP/DXF、读写文档、截图）
    pub allow_disk_io: bool,
}

/// AI 工具结构化返回结果
#[derive(Debug, Clone)]
pub struct AiToolResult {
    /// 结构化 JSON 返回负载
    pub payload: Value,
    /// 本次操作直接触及或生成的构件节点 ID（供桌面视口高亮聚焦）
    pub touched_node_id: Option<NodeId>,
    /// 单行人类可读摘要
    pub summary_line: String,
}

/// 统一工具分派入口（错误码兼容 JSON-RPC 2.0：`-32601` 未知工具，`-32602` 参数无效，`-32002` 路径越界，`-32000` 业务错误）
pub fn dispatch_ai_tool(
    engine: &mut PvEngine,
    name: &str,
    args: &Value,
    ctx: &AiToolContext<'_>,
) -> Result<AiToolResult, (i32, String)> {
    handlers::dispatch_inner(engine, name, args, ctx)
}

/// 穷举提取 `EngineCommand` 中全部磁盘读写路径（无通配臂，新增含路径命令变体时编译期强制登记）
#[must_use]
pub fn command_path_fields(cmd: &EngineCommand) -> Vec<&str> {
    match cmd {
        EngineCommand::SaveDocument { path }
        | EngineCommand::ExportGhpv { path }
        | EngineCommand::LoadDocument { path }
        | EngineCommand::ExportSw6Transfer { path }
        | EngineCommand::ExportNozzleDataCsv { path } => vec![path.as_str()],
        EngineCommand::LoadReferenceMesh { path, .. }
        | EngineCommand::ExportStep { path, .. }
        | EngineCommand::ExportDxf { path, .. }
        | EngineCommand::ExportDwg { path, .. }
        | EngineCommand::ExportFabricationDxf { path, .. }
        | EngineCommand::ExportVisibleProjectionDxf { path, .. }
        | EngineCommand::ExportMesh { path, .. }
        | EngineCommand::ExportHlrIsometricDxf { path, .. }
        | EngineCommand::ExportFeaInp { path, .. }
        | EngineCommand::ExportPdmsMacro { path, .. }
        | EngineCommand::ExportHtmlDelivery { path, .. } => vec![path.as_str()],
        EngineCommand::ExportFoundationPackage {
            dxf_path, csv_path, ..
        } => vec![dxf_path.as_str(), csv_path.as_str()],
        EngineCommand::ExportDeliveryBundle { output_dir, .. }
        | EngineCommand::ExportPartDrawings { output_dir, .. } => vec![output_dir.as_str()],
        EngineCommand::BatchTransaction { commands, .. } => {
            commands.iter().flat_map(command_path_fields).collect()
        }
        EngineCommand::GenerateCappCard { output_md_path } => output_md_path
            .as_deref()
            .map(|p| vec![p])
            .unwrap_or_default(),
        EngineCommand::CrossCheckSw6 { sw6_json_path } => vec![sw6_json_path.as_str()],
        EngineCommand::NewEmptyDocument
        | EngineCommand::OpenPreset { .. }
        | EngineCommand::AddAssemblyPoint { .. }
        | EngineCommand::ToggleOrientation { .. }
        | EngineCommand::AppendMainComponent { .. }
        | EngineCommand::UpdateMainComponent { .. }
        | EngineCommand::AttachToMain { .. }
        | EngineCommand::DeleteNode { .. }
        | EngineCommand::FlipEllipticalHead { .. }
        | EngineCommand::SetPartVisual { .. }
        | EngineCommand::SetMfgStage { .. }
        | EngineCommand::UpdateMfgStatus { .. }
        | EngineCommand::SetWorkMode { .. }
        | EngineCommand::UpdateLining { .. }
        | EngineCommand::ToggleStressTubeBundle
        | EngineCommand::AddReviewNote { .. }
        | EngineCommand::ToggleNoteResolved { .. }
        | EngineCommand::SaveCheckpoint { .. }
        | EngineCommand::RestoreCheckpoint { .. }
        | EngineCommand::ShowAllParts
        | EngineCommand::IsolatePart { .. }
        | EngineCommand::ToggleSubPartVisible { .. }
        | EngineCommand::IsolateSubPart { .. }
        | EngineCommand::SetComponentStandard { .. }
        | EngineCommand::AutoAssignColors
        | EngineCommand::ComputeQuote { .. }
        | EngineCommand::UpdatePricingProfile { .. }
        | EngineCommand::InspectWeldSummary
        | EngineCommand::BatchAddTowerPlatforms { .. }
        | EngineCommand::RunStorageTankCalc { .. }
        | EngineCommand::RunSphereTankCalc { .. }
        | EngineCommand::RunSiloCalc { .. }
        | EngineCommand::RunWoundTubeCalc { .. }
        | EngineCommand::InsertMainComponent { .. }
        | EngineCommand::MoveMainComponent { .. }
        | EngineCommand::DuplicateNode { .. }
        | EngineCommand::UpdateAttachment { .. }
        | EngineCommand::UpdateAssemblyPoint { .. }
        | EngineCommand::DuplicateAssemblyPoint { .. }
        | EngineCommand::DeleteAssemblyPoint { .. }
        | EngineCommand::BatchAttachNozzles { .. }
        | EngineCommand::ApplyNozzleSchedule { .. }
        | EngineCommand::GenerateFromWizard { .. }
        | EngineCommand::UpdateProjectMeta { .. }
        | EngineCommand::UpdateMaterialPreset { .. }
        | EngineCommand::SetNodeCladAndDesignCond { .. }
        | EngineCommand::SetMainPartExtraMeta { .. }
        | EngineCommand::SetPlatformDetailSpec { .. }
        | EngineCommand::UpdateEnterpriseProfile { .. }
        | EngineCommand::InsertReusableComponent { .. }
        | EngineCommand::ApplyMaterialToNode { .. }
        | EngineCommand::ApplyMaterialToAllShells { .. }
        | EngineCommand::ToggleReferenceMeshesVisible
        | EngineCommand::ClearReferenceMeshes
        | EngineCommand::Undo
        | EngineCommand::Redo => Vec::new(),
    }
}

/// 解析并校验工作区白名单路径：拒绝 `..` 逃逸、根外绝对路径与经符号链接逃逸（含目标尚不存在的场景）
pub fn resolve_workspace_path_in(root: &Path, raw: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    let root_c = root
        .canonicalize()
        .map_err(|_| format!("工作区根 {} 不存在或不可访问", root.display()))?;
    let given = Path::new(raw);
    let joined = if given.is_absolute() {
        given.to_path_buf()
    } else {
        root_c.join(given)
    };

    let mut parts: Vec<Component> = Vec::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !parts
                    .last()
                    .is_some_and(|c| matches!(c, Component::Normal(_)))
                {
                    return Err(format!("路径 {raw} 逃逸工作区根 {}", root_c.display()));
                }
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    let mut norm = PathBuf::new();
    let mut it = parts.iter().peekable();
    if let Some(Component::Prefix(p)) = it.next() {
        norm = PathBuf::from(format!(
            "{}{}",
            p.as_os_str().to_string_lossy(),
            std::path::MAIN_SEPARATOR_STR
        ));
    } else if it.peek().is_some() {
        norm = PathBuf::from(std::path::MAIN_SEPARATOR_STR);
    }
    for comp in it {
        if let Component::Normal(n) = comp {
            norm.push(n);
        }
    }

    let (ancestor, rest) = split_deepest_existing(&norm);
    let real = std::fs::canonicalize(&ancestor)
        .map_err(|_| format!("路径 {raw} 经失效符号链接或不可访问，已拒绝"))?;
    let mut resolved = real;
    for seg in rest {
        resolved.push(seg);
    }
    if !resolved.starts_with(&root_c) {
        return Err(format!(
            "路径 {raw} 超出工作区白名单 {}（含经符号链接逃逸；如需扩展请设置 PVSTUDIO_WORKSPACE）",
            root_c.display()
        ));
    }
    Ok(resolved)
}

fn split_deepest_existing(p: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    let mut ancestor = p.to_path_buf();
    let mut rest = Vec::new();
    while std::fs::symlink_metadata(&ancestor).is_err() {
        let (Some(name), Some(parent)) = (ancestor.file_name(), ancestor.parent()) else {
            break;
        };
        rest.push(name.to_os_string());
        ancestor = parent.to_path_buf();
    }
    rest.reverse();
    (ancestor, rest)
}

/// 全部 MCP 工具定义列表（供 `tools/list` 返回）
#[must_use]
pub fn ai_tool_definitions() -> Value {
    json!([
        {
            "name": "skill_reference",
            "description": "获取 HuyangPV 压力容器参数化建模工作流、命令模板、行业标准与避坑指南（首次建机或复杂改型建议先调用）",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "enum": ["overview", "modeling", "commands", "standards", "pitfalls", "all"] }
                }
            }
        },
        {
            "name": "list_commands",
            "description": "列出或按关键词过滤 PVStudio 中央引擎注册命令",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "filter": { "type": "string", "description": "按 id/标题/说明子串过滤" },
                    "category": { "type": "string", "description": "按分组名过滤" },
                    "compact": { "type": "boolean" },
                    "limit": { "type": "integer" }
                }
            }
        },
        {
            "name": "describe_command",
            "description": "查询单条命令或 EngineCommand 变体的详细文档与 JSON 参数 Schema",
            "inputSchema": {
                "type": "object",
                "required": ["command"],
                "properties": {
                    "command": { "type": "string" }
                }
            }
        },
        {
            "name": "inspect_design",
            "description": "全面查看当前设备状态：工况参数、装配点、主/附属件参数与测量、当前选中构件(selection)、撤销深度、DRC 门禁问题与碰撞告警",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "bodies": { "description": "true(默认) | \"names\" | false" },
                    "measure": { "type": "boolean" },
                    "include_drc": { "type": "boolean" },
                    "include_clashes": { "type": "boolean" }
                }
            }
        },
        {
            "name": "measure",
            "description": "精确测量整机/单件（重量、体积、表面积、质心、包围盒）或任意两构件间三维最小表面净距与中心距",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node": { "description": "单个节点 ID（整数）或位号/名称（如 N1）" },
                    "items": { "type": "array", "minItems": 2, "maxItems": 2, "description": "测距的两个节点引用，如 [\"N1\", \"N2\"]" },
                    "summary": { "type": "boolean" }
                }
            }
        },
        {
            "name": "batch",
            "description": "原子批量执行多条建模或校验步骤，支持失败自动回滚(rollback)、每步耗时(timings)与预期重量/节点/碰撞/包络断言(expect)",
            "inputSchema": {
                "type": "object",
                "required": ["commands"],
                "properties": {
                    "commands": {
                        "type": "array",
                        "items": { "type": "object" },
                        "description": "每项为 {command, params} 或直接是 EngineCommand JSON"
                    },
                    "rollback": { "type": "boolean", "description": "任一步骤报错时是否自动回滚，默认 true" },
                    "timings": { "type": "boolean" },
                    "expect": {
                        "type": "object",
                        "properties": {
                            "dry_weight_kg": { "type": "number" },
                            "tol": { "type": "number" },
                            "node_count": { "type": "integer" },
                            "max_clashes": { "type": "integer" },
                            "bbox": { "type": "object" }
                        }
                    }
                }
            }
        },
        {
            "name": "check_parameters",
            "description": "无痕参数试算：临时应用压力/温度/腐蚀裕量或命令变更，对比变更前后重量/包络/DRC/碰撞影响并强制精准还原原模型(restored=true)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "changes": {
                        "type": "object",
                        "properties": {
                            "design_pressure_a_mpa": { "type": "number" },
                            "design_temp_a_c": { "type": "number" },
                            "corr_allow_a_mm": { "type": "number" },
                            "fluid_density_kg_m3": { "type": "number" },
                            "medium": { "type": "string" }
                        }
                    },
                    "commands": { "type": "array", "items": { "type": "object" } }
                }
            }
        },
        {
            "name": "screenshot",
            "description": "使用纯 Rust 无头软光栅化器渲染当前设备 PNG 预览图，支持指定视角 view 与 X-Ray 透视",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "view": { "type": "string", "enum": ["iso", "home", "front", "back", "left", "right", "top", "bottom", "fit"] },
                    "show_fasteners_gaskets": { "type": "boolean" },
                    "xray": { "type": "boolean" }
                }
            }
        },
        {
            "name": "undo",
            "description": "撤销当前文档上一步操作",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "redo",
            "description": "重做当前文档撤销的操作",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "save_checkpoint",
            "description": "为当前文档保存一个命名恢复点（检查点）",
            "inputSchema": {
                "type": "object",
                "properties": { "label": { "type": "string" } }
            }
        },
        {
            "name": "restore_checkpoint",
            "description": "回退恢复至指定索引的命名检查点",
            "inputSchema": {
                "type": "object",
                "required": ["index"],
                "properties": { "index": { "type": "integer" } }
            }
        },
        {
            "name": "documents",
            "description": "列出当前打开的所有多文档标签页与激活索引",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "new_design",
            "description": "新建空白设备或打开内置标准工程模板（3e128/e205/aes/y101/v1101/tank/sphere/silo/wound）",
            "inputSchema": {
                "type": "object",
                "properties": { "preset": { "type": "string" } }
            }
        },
        {
            "name": "open",
            "description": "打开工作区内的 .pvdoc / .ghpv / .sc 工程文件",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string" } }
            }
        },
        {
            "name": "save",
            "description": "保存当前激活文档到工作区路径",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string" } }
            }
        },
        {
            "name": "inspect_tree",
            "description": "查询当前激活压力容器文档的装配树、三态重量、重心与 TSG 21 划类",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "check_clash",
            "description": "检查当前压力容器三维硬碰撞与 50mm 安全净距告警",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "compute_quote",
            "description": "执行 14 列报价与焊材定额核算（可选传入 PricingProfile JSON）",
            "inputSchema": {
                "type": "object",
                "properties": { "profile": { "type": "object" } }
            }
        },
        {
            "name": "export_step",
            "description": "导出 ISO 10303-21 STEP AP214 模型（支持 piping_simplified / assembly_instanced / full_expanded）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "mode": { "type": "string", "enum": ["piping_simplified", "assembly_instanced", "full_expanded"] }
                }
            }
        },
        {
            "name": "export_dxf",
            "description": "导出 AutoCAD R12 (AC1009) 2D DXF 施工图（含展开排板与四大工程表）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "include_unfold": { "type": "boolean" }
                }
            }
        },
        {
            "name": "export_dwg",
            "description": "导出原生二进制 AutoCAD 2018 (AC1032) .dwg 2D 工程施工图（零外部转换器依赖）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "include_unfold": { "type": "boolean" }
                }
            }
        },
        {
            "name": "export_part_drawings",
            "description": "批量导出独立部件制造图集（管板/支座/法兰人孔/筒节封头，支持 DXF + 原生 DWG）",
            "inputSchema": {
                "type": "object",
                "required": ["output_dir"],
                "properties": {
                    "output_dir": { "type": "string" },
                    "also_export_dwg": { "type": "boolean" },
                    "selected_part_nos": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "可选：仅导出指定零件图号列表，省略时导出全部"
                    }
                }
            }
        },
        {
            "name": "export_fabrication_dxf",
            "description": "导出 AutoCAD R12 (AC1009) 独立车间制造排板与开孔下料图 DXF",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "plate_width_mm": { "type": "number" },
                    "min_long_seam_stagger_mm": { "type": "number" }
                }
            }
        },
        {
            "name": "export_mesh",
            "description": "导出 STL/3MF/GLB 高精度三维网格（支持 standard 2e-4 / fine 5e-5 / finest 1e-5 精度）",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "format": { "type": "string", "enum": ["stl", "stla", "3mf", "glb"] },
                    "quality": { "type": "string", "enum": ["standard", "fine", "finest"] },
                    "chord_mm": { "type": "number" },
                    "include_fasteners": { "type": "boolean" }
                }
            }
        },
        {
            "name": "export_hlr_dxf",
            "description": "导出基于 SolidCore 真三维 B-Rep 消隐算法的等轴测/标准正交视图 DXF",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "view": { "type": "string", "enum": ["iso_front_right", "iso_front_left", "front", "top", "right"] },
                    "show_hidden_lines": { "type": "boolean" }
                }
            }
        },
        {
            "name": "build_from_spec",
            "description": "按 DesignSpec JSON 经命令引擎构建设备并返回自检首报（差异/DRC/不变量）",
            "inputSchema": {
                "type": "object",
                "required": ["spec_json"],
                "properties": { "spec_json": { "type": "object" } }
            }
        },
        {
            "name": "extract_spec",
            "description": "从当前激活文档反提 DesignSpec（模型 → 规格方向）",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "selfcheck",
            "description": "对当前激活文档按给定 DesignSpec 执行自检（差异/DRC/不变量），不重新构建",
            "inputSchema": {
                "type": "object",
                "required": ["spec_json"],
                "properties": { "spec_json": { "type": "object" } }
            }
        },
        {
            "name": "export_designspec_schema",
            "description": "导出 DesignSpec JSON Schema（宿主 Agent 生成规格的契约）",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "record_correction",
            "description": "记录用户对规划建议值的修正（仅存本地 corrections.jsonl）",
            "inputSchema": {
                "type": "object",
                "required": ["field_path", "suggested", "confirmed"],
                "properties": {
                    "field_path": { "type": "string" },
                    "suggested": { "type": "string" },
                    "confirmed": { "type": "string" }
                }
            }
        },
        {
            "name": "save_template",
            "description": "把当前文档存为参数化参考底模（供规划器检索继承）",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } }
            }
        },
        {
            "name": "list_templates",
            "description": "列出参考底模库（空库自动从内置预置播种）",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "plan_from_template",
            "description": "确定性模板规划器：自然语言/CSV → DesignSpec（零 LLM，底模检索继承）",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "nl": { "type": "string" },
                    "csv": { "type": "string" }
                }
            }
        },
        {
            "name": "execute",
            "description": "分派强类型 EngineCommand JSON 执行建模、改型、切换模板或报工",
            "inputSchema": {
                "type": "object",
                "required": ["command"],
                "properties": { "command": { "type": "object" } }
            }
        }
    ])
}

/// 面向内置桌面 LLM 的精选 OpenAI Tool-Calling 工具定义（控制提示词长度同时覆盖全自检闭环）
#[must_use]
pub fn openai_tool_definitions() -> Value {
    let keep = [
        "skill_reference",
        "list_commands",
        "describe_command",
        "inspect_design",
        "measure",
        "check_clash",
        "batch",
        "check_parameters",
        "build_from_spec",
        "plan_from_template",
        "compute_quote",
        "save_checkpoint",
        "restore_checkpoint",
        "undo",
        "redo",
        "execute",
    ];
    let defs = ai_tool_definitions();
    let arr = defs.as_array().cloned().unwrap_or_default();
    let wrapped: Vec<Value> = arr
        .into_iter()
        .filter(|item| {
            item.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| keep.contains(&n))
        })
        .map(|item| {
            json!({
                "type": "function",
                "function": {
                    "name": item.get("name").cloned().unwrap_or(Value::Null),
                    "description": item.get("description").cloned().unwrap_or(Value::Null),
                    "parameters": item.get("inputSchema").cloned().unwrap_or_else(|| json!({"type": "object", "properties": {}})),
                }
            })
        })
        .collect();
    Value::Array(wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_tools_inspect_measure_batch_check_params_and_screenshot_work() -> Result<(), String> {
        let mut engine = PvEngine::new();
        let ws = std::env::temp_dir().join(format!("pv_ai_tools_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).map_err(|e| e.to_string())?;
        let ctx = AiToolContext {
            workspace_root: Some(&ws),
            allow_disk_io: true,
        };

        // 1. skill_reference & list_commands & describe_command
        let skill = dispatch_ai_tool(
            &mut engine,
            "skill_reference",
            &json!({ "topic": "overview" }),
            &ctx,
        )
        .map_err(|(_, m)| m)?;
        assert!(
            skill.payload["overview"]
                .as_str()
                .is_some_and(|s| s.contains("inspect_design"))
        );

        let cmds = dispatch_ai_tool(
            &mut engine,
            "list_commands",
            &json!({ "filter": "cylinder", "compact": true, "limit": 10 }),
            &ctx,
        )
        .map_err(|(_, m)| m)?;
        assert!(cmds.payload["count"].as_u64().unwrap_or(0) >= 1);

        let desc = dispatch_ai_tool(
            &mut engine,
            "describe_command",
            &json!({ "command": "AppendMainComponent" }),
            &ctx,
        )
        .map_err(|(_, m)| m)?;
        assert!(desc.payload["engine_command_variant_schema"].is_object());

        // 2. inspect_design 携带 selection 与 undo_depth
        let insp = dispatch_ai_tool(
            &mut engine,
            "inspect_design",
            &json!({ "bodies": "names" }),
            &ctx,
        )
        .map_err(|(_, m)| m)?;
        assert!(insp.payload["selection"].is_object());
        assert_eq!(insp.payload["undo_depth"].as_u64(), Some(0));
        let orig_wt = insp.payload["summary"]["dry_weight_kg"]
            .as_f64()
            .ok_or("缺少 dry_weight_kg")?;
        assert!(orig_wt > 100.0);

        // 3. measure：单机概览与两构件间最小净距/中心距
        let meas_all = dispatch_ai_tool(&mut engine, "measure", &json!({ "summary": true }), &ctx)
            .map_err(|(_, m)| m)?;
        assert!(
            meas_all.payload["total"]["dry_weight_kg"]
                .as_f64()
                .is_some()
        );

        let tab = engine.current().ok_or("缺少激活文档")?;
        let mut att_names: Vec<String> = tab
            .doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .filter(|a| tab.scene.parts.iter().any(|p| p.node_id == a.id))
            .map(|a| a.name.clone())
            .collect();
        att_names.truncate(2);
        if att_names.len() == 2 {
            let pair_m = dispatch_ai_tool(
                &mut engine,
                "measure",
                &json!({ "items": [&att_names[0], &att_names[1]] }),
                &ctx,
            )
            .map_err(|(_, m)| m)?;
            assert!(pair_m.payload["center_distance_mm"].as_f64().is_some());
            assert!(pair_m.payload["min_surface_distance_mm"].as_f64().is_some());
        }

        // 4. check_parameters：试改设计压力并精确无痕还原
        let orig_p = engine
            .current()
            .ok_or("no tab")?
            .doc
            .meta
            .design_pressure_a_mpa;
        let cp = dispatch_ai_tool(
            &mut engine,
            "check_parameters",
            &json!({ "changes": { "design_pressure_a_mpa": orig_p + 2.0 } }),
            &ctx,
        )
        .map_err(|(_, m)| m)?;
        assert_eq!(cp.payload["restored"].as_bool(), Some(true));
        let after_p = engine
            .current()
            .ok_or("no tab")?
            .doc
            .meta
            .design_pressure_a_mpa;
        assert!(
            (after_p - orig_p).abs() < 1e-9,
            "check_parameters 后原文档压力应精准还原"
        );

        // 5. batch：失败自动回滚不留脏状态，且 expect 超差时返回错误
        let before_nodes = engine.current().ok_or("no tab")?.doc.total_node_count();
        let fail_batch = dispatch_ai_tool(
            &mut engine,
            "batch",
            &json!({
                "rollback": true,
                "commands": [
                    { "command": "save_checkpoint", "params": { "label": "应被回滚" } },
                    { "command": "nonexistent_tool", "params": {} }
                ]
            }),
            &ctx,
        );
        assert!(fail_batch.is_err());
        let err_str = fail_batch.err().map(|(_, m)| m).unwrap_or_default();
        assert!(
            err_str.contains("\"rolled_back\": true"),
            "失败批量应回滚: {err_str}"
        );
        assert_eq!(
            engine.current().ok_or("no tab")?.doc.total_node_count(),
            before_nodes
        );
        assert!(
            engine.current().ok_or("no tab")?.doc.checkpoints.is_empty(),
            "回滚后检查点应还原为空"
        );

        let expect_fail = dispatch_ai_tool(
            &mut engine,
            "batch",
            &json!({
                "commands": [{ "command": "measure", "params": { "summary": true } }],
                "expect": { "dry_weight_kg": 1.0, "tol": 0.01 }
            }),
            &ctx,
        );
        assert!(expect_fail.is_err());
        assert!(
            expect_fail
                .err()
                .map(|(_, m)| m)
                .unwrap_or_default()
                .contains("mismatch"),
            "expect 偏差应报告 mismatch"
        );

        // 6. screenshot（指定 front 视图）
        let shot = dispatch_ai_tool(
            &mut engine,
            "screenshot",
            &json!({ "path": "out/front.png", "width": 160, "height": 120, "view": "front" }),
            &ctx,
        )
        .map_err(|(_, m)| m)?;
        assert!(shot.payload["path"].as_str().is_some());
        assert!(ws.join("out/front.png").exists());

        let _ = std::fs::remove_dir_all(&ws);
        Ok(())
    }
}
