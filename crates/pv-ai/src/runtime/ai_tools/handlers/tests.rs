use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDirs {
    root: PathBuf,
    workspace: PathBuf,
    outside: PathBuf,
}

impl TestDirs {
    fn new(label: &str) -> Result<Self, String> {
        let unique = format!(
            "pv_ai_en02_{}_{}_{}",
            std::process::id(),
            label,
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        );
        let root = std::env::temp_dir().join(unique);
        let workspace = root.join("allowed");
        let outside = root.join("outside");
        std::fs::create_dir_all(&workspace).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&outside).map_err(|e| e.to_string())?;
        Ok(Self {
            root,
            workspace,
            outside,
        })
    }

    fn ctx(&self) -> AiToolContext<'_> {
        AiToolContext {
            workspace_root: Some(&self.workspace),
            allow_disk_io: true,
        }
    }

    fn assert_only_workspace_write(&self, relative: &str) -> Result<(), String> {
        assert!(
            self.workspace.join(relative).is_file(),
            "工作区内应生成 {relative}"
        );
        assert!(
            !self.outside.join(relative).exists(),
            "工作区外不得生成 {relative}"
        );
        Ok(())
    }
}

impl Drop for TestDirs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn execute(
    engine: &mut PvEngine,
    command: Value,
    ctx: &AiToolContext<'_>,
) -> Result<AiToolResult, (i32, String)> {
    dispatch_inner(engine, "execute", &json!({ "command": command }), ctx)
}

fn run_with_outside_cwd(
    test_name: &str,
    label: &str,
    scenario: fn(&TestDirs) -> Result<(), String>,
) -> Result<(), String> {
    if let Ok(root) = std::env::var("PV_AI_EN02_TEST_ROOT") {
        std::env::set_current_dir(Path::new(&root).join("outside")).map_err(|e| e.to_string())?;
        let root = PathBuf::from(root);
        let dirs = TestDirs {
            workspace: root.join("allowed"),
            outside: root.join("outside"),
            root,
        };
        return scenario(&dirs);
    }

    let dirs = TestDirs::new(label)?;
    let thread = std::thread::current();
    let full_name = thread.name().unwrap_or(test_name).to_string();
    let status = std::process::Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .args(["--exact", &full_name, "--nocapture"])
        .env("PV_AI_EN02_TEST_ROOT", &dirs.root)
        .status()
        .map_err(|e| e.to_string())?;
    assert!(status.success(), "cwd 隔离回归测试失败: {full_name}");
    Ok(())
}

fn save_scenario(dirs: &TestDirs) -> Result<(), String> {
    assert_ne!(
        std::env::current_dir().map_err(|e| e.to_string())?,
        dirs.workspace
    );
    let mut engine = PvEngine::new();
    dispatch_inner(
        &mut engine,
        "save",
        &json!({ "path": "model.pvdoc" }),
        &dirs.ctx(),
    )
    .map_err(|(_, message)| message)?;
    dirs.assert_only_workspace_write("model.pvdoc")
}

#[test]
fn save_uses_workspace_root_when_cwd_differs() -> Result<(), String> {
    run_with_outside_cwd(
        "save_uses_workspace_root_when_cwd_differs",
        "save",
        save_scenario,
    )
}

fn export_scenario(dirs: &TestDirs) -> Result<(), String> {
    let mut engine = PvEngine::new();
    dispatch_inner(
        &mut engine,
        "export_step",
        &json!({ "path": "model.stp" }),
        &dirs.ctx(),
    )
    .map_err(|(_, message)| message)?;
    dirs.assert_only_workspace_write("model.stp")
}

#[test]
fn export_uses_workspace_root_when_cwd_differs() -> Result<(), String> {
    run_with_outside_cwd(
        "export_uses_workspace_root_when_cwd_differs",
        "export",
        export_scenario,
    )
}

fn execute_save_scenario(dirs: &TestDirs) -> Result<(), String> {
    let mut engine = PvEngine::new();
    execute(
        &mut engine,
        json!({ "SaveDocument": { "path": "model.pvdoc" } }),
        &dirs.ctx(),
    )
    .map_err(|(_, message)| message)?;
    dirs.assert_only_workspace_write("model.pvdoc")
}

#[test]
fn execute_save_uses_canonical_workspace_path() -> Result<(), String> {
    run_with_outside_cwd(
        "execute_save_uses_canonical_workspace_path",
        "execute_save",
        execute_save_scenario,
    )
}

fn execute_export_scenario(dirs: &TestDirs) -> Result<(), String> {
    let mut engine = PvEngine::new();
    execute(
        &mut engine,
        json!({ "ExportNozzleDataCsv": { "path": "nozzles.csv" } }),
        &dirs.ctx(),
    )
    .map_err(|(_, message)| message)?;
    dirs.assert_only_workspace_write("nozzles.csv")
}

#[test]
fn execute_export_uses_canonical_workspace_path() -> Result<(), String> {
    run_with_outside_cwd(
        "execute_export_uses_canonical_workspace_path",
        "execute_export",
        execute_export_scenario,
    )
}

fn execute_paths_scenario(dirs: &TestDirs) -> Result<(), String> {
    let mut engine = PvEngine::new();
    execute(
        &mut engine,
        json!({
            "ExportFoundationPackage": {
                "dxf_path": "drawing.dxf",
                "csv_path": "loads.csv",
                "encoding": "Utf8"
            }
        }),
        &dirs.ctx(),
    )
    .map_err(|(_, message)| message)?;
    dirs.assert_only_workspace_write("drawing.dxf")?;
    dirs.assert_only_workspace_write("loads.csv")?;

    execute(
        &mut engine,
        json!({ "GenerateCappCard": { "output_md_path": "capp.md" } }),
        &dirs.ctx(),
    )
    .map_err(|(_, message)| message)?;
    dirs.assert_only_workspace_write("capp.md")
}

#[test]
fn execute_export_converts_every_path_field() -> Result<(), String> {
    run_with_outside_cwd(
        "execute_export_converts_every_path_field",
        "execute_paths",
        execute_paths_scenario,
    )
}

#[test]
fn execute_rejects_parent_traversal_and_symlink_escape() -> Result<(), String> {
    let dirs = TestDirs::new("execute_reject")?;
    let mut engine = PvEngine::new();
    let traversal = execute(
        &mut engine,
        json!({ "SaveDocument": { "path": "../outside/model.pvdoc" } }),
        &dirs.ctx(),
    );
    assert_eq!(traversal.err().map(|(code, _)| code), Some(-32002));
    assert!(!dirs.outside.join("model.pvdoc").exists());

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&dirs.outside, dirs.workspace.join("escape"))
            .map_err(|e| e.to_string())?;
        let symlink = execute(
            &mut engine,
            json!({ "ExportNozzleDataCsv": { "path": "escape/nozzles.csv" } }),
            &dirs.ctx(),
        );
        assert_eq!(symlink.err().map(|(code, _)| code), Some(-32002));
        assert!(!dirs.outside.join("nozzles.csv").exists());
    }
    Ok(())
}

#[test]
fn inspect_history_compact_and_batch_dry_run_optimistic_lock_work() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let (tab_uid, rev0) = engine
        .current()
        .map(|t| (t.tab_uid, t.scene.revision))
        .ok_or_else(|| "no active tab".to_string())?;
    let ctx = AiToolContext {
        workspace_root: None,
        allow_disk_io: false,
    };

    // 1. 乐观锁不匹配应立即拒绝
    let wrong_lock = crate::runtime::ai_tools::dispatch_ai_tool(
        &mut engine,
        "batch",
        &json!({
            "expected_tab_uid": tab_uid + 999,
            "commands": [{ "command": "AutoAssignColors" }]
        }),
        &ctx,
    );
    assert!(wrong_lock.is_err());

    // 2. dry_run=true 执行并评估 expect 后无痕回滚，revision 与撤销深度不变
    let dry = crate::runtime::ai_tools::dispatch_ai_tool(
        &mut engine,
        "batch",
        &json!({
            "dry_run": true,
            "expected_tab_uid": tab_uid,
            "expected_revision": rev0,
            "commands": [{ "command": "AutoAssignColors" }]
        }),
        &ctx,
    )
    .map_err(|(_, m)| m)?;
    assert_eq!(dry.payload["dry_run"], json!(true));
    assert_eq!(dry.payload["rolled_back"], json!(true));
    assert_eq!(
        engine.current().map(|t| (t.scene.revision, t.undo_depth())),
        Some((rev0, 0))
    );

    // 3. 正式 batch 写入步骤并查 inspect_design(history=true, compact_summary=true)
    let _ = crate::runtime::ai_tools::dispatch_ai_tool(
        &mut engine,
        "batch",
        &json!({
            "commands": [{ "command": "AutoAssignColors" }]
        }),
        &ctx,
    )
    .map_err(|(_, m)| m)?;
    let insp = crate::runtime::ai_tools::dispatch_ai_tool(
        &mut engine,
        "inspect_design",
        &json!({ "bodies": false, "history": true, "compact_summary": true }),
        &ctx,
    )
    .map_err(|(_, m)| m)?;
    assert_eq!(insp.payload["tab_uid"], json!(tab_uid));
    assert_eq!(insp.payload["history"]["undo_depth"], json!(1));
    assert!(insp.payload["compact_summary"]["main_parts"].is_array());
    Ok(())
}

#[test]
fn batch_errors_preserve_document_and_history_or_settle_partial_commit() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let ctx = AiToolContext {
        workspace_root: None,
        allow_disk_io: false,
    };
    let save = |engine: &mut PvEngine, label: &str| {
        engine
            .try_dispatch(EngineCommand::SaveCheckpoint {
                label: label.to_string(),
            })
            .map_err(|e| e.to_string())
    };
    save(&mut engine, "保留快照")?;
    save(&mut engine, "可重做快照")?;
    engine
        .try_dispatch(EngineCommand::Undo)
        .map_err(|e| e.to_string())?;
    let before = engine.current().ok_or("missing tab")?.clone();
    let edit = json!({ "command": SAVE_SNAPSHOT_TOOL, "params": { "label": "新快照" } });
    let missing_node = json!({ "DeleteNode": { "node_id": u64::MAX } });
    for (step, rollback, code) in [
        (json!(5), false, -32602),
        (json!({ "DeleteNode": {} }), false, -32602),
        (json!({ "command": "batch" }), false, -32602),
        (
            json!({ "command": "compute_quote", "params": { "profile": 5 } }),
            false,
            -32602,
        ),
        (missing_node.clone(), true, -32000),
    ] {
        let args = json!({ "commands": [edit, step], "rollback": rollback });
        assert_eq!(
            handle_batch(&mut engine, &args, &ctx).err().map(|(c, _)| c),
            Some(code)
        );
        let tab = engine.current().ok_or("missing tab")?;
        assert_eq!(tab.doc, before.doc);
        assert_eq!(tab.scene.revision, before.scene.revision);
        assert_eq!(tab.undo_depth(), 1);
        assert_eq!(tab.redo_depth(), 1);
        assert_eq!(
            tab.operation_history().collect::<Vec<_>>(),
            before.operation_history().collect::<Vec<_>>()
        );
        assert_eq!(tab.last_redo_label(), before.last_redo_label());
    }

    let args = json!({ "commands": [edit, missing_node], "rollback": false });
    assert_eq!(
        handle_batch(&mut engine, &args, &ctx).err().map(|(c, _)| c),
        Some(-32000)
    );
    let tab = engine.current().ok_or("missing tab")?;
    assert_eq!(tab.doc.checkpoints.len(), 2);
    assert_eq!(tab.undo_depth(), 2);
    assert_eq!(tab.redo_depth(), 0);
    engine
        .try_dispatch(EngineCommand::Undo)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        engine.current().ok_or("missing tab")?.doc.checkpoints,
        before.doc.checkpoints
    );
    engine
        .try_dispatch(EngineCommand::Redo)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        engine.current().ok_or("missing tab")?.doc.checkpoints.len(),
        2
    );
    Ok(())
}
