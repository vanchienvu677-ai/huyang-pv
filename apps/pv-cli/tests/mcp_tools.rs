//! MCP 工具面契约：path 白名单、规格构建闭环工具、Schema 导出、节点 ID。
use pv_cli::mcp::handle_mcp_request;
use serde_json::{Value, json};

fn call(engine: &mut pv_engine::PvEngine, name: &str, args: Value) -> Result<Value, String> {
    let resp = handle_mcp_request(
        engine,
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                "params":{"name":name,"arguments":args}}),
    )
    .ok_or("无响应")?;
    if let Some(err) = resp.get("error") {
        return Err(err.get("message").and_then(Value::as_str).unwrap_or("未知错误").to_string());
    }
    let result = &resp["result"];
    let text = result["content"][0]["text"]
        .as_str()
        .ok_or("无 text 内容")?;
    serde_json::from_str::<Value>(text).map_err(|e| format!("内层 JSON 解析失败: {e}"))
}

fn valid_spec_json() -> Value {
    json!({
        "spec_version": 1,
        "identity": {"equipment_tag":"V-921","equipment_name":"白名单测试卧罐","client":"合成"},
        "kind": "HorizontalVessel",
        "conditions": {
            "design_pressure_a_mpa": {"value": 1.0, "provenance": {"kind":"UserGiven"}},
            "design_temp_a_c": {"value": 120.0, "provenance": {"kind":"UserGiven"}},
            "corr_allow_a_mm": {"value": 1.0, "provenance": {"kind":"UserGiven"}},
            "weld_joint_efficiency": {"value": 0.85, "provenance": {"kind":"UserGiven"}},
            "medium": "水"
        },
        "shell": {
            "di_mm": {"value": 1600.0, "provenance": {"kind":"UserGiven"}},
            "straight_length_mm": {"value": 4000.0, "provenance": {"kind":"UserGiven"}},
            "thickness_mm": {"value": 14.0, "provenance": {"kind":"UserGiven"}},
            "material": {"value": "Q345R", "provenance": {"kind":"UserGiven"}}
        },
        "heads": [],
        "nozzles": [{
            "name": "N1",
            "dn_mm": {"value": 100.0, "provenance": {"kind":"UserGiven"}},
            "projection_mm": {"value": 150.0, "provenance": {"kind":"UserGiven"}},
            "wall_thickness_mm": {"value": 4.0, "provenance": {"kind":"UserGiven"}},
            "axial_offset_mm": {"value": 1200.0, "provenance": {"kind":"UserGiven"}},
            "angle_deg": {"value": 90.0, "provenance": {"kind":"UserGiven"}},
            "pn_mpa": {"value": 1.0, "provenance": {"kind":"UserGiven"}},
            "material": {"value": "20#", "provenance": {"kind":"UserGiven"}}
        }],
        "supports": {"kind":"Saddle","count":2,
            "material":{"value":"Q235B","provenance":{"kind":"UserGiven"}}}
    })
}

/// 白名单：`..` 逃逸与外部绝对路径必须被拒绝（不落盘即拒绝）
#[test]
fn path_whitelist_rejects_escapes() {
    let mut engine = pv_engine::PvEngine::new();
    let escape = call(&mut engine, "export_step", json!({"path": "../../tmp/evil.step"}));
    assert!(escape.is_err(), "相对逃逸必须被拒绝");
    let abs = call(&mut engine, "screenshot", json!({"path": "/tmp/pvstudio-evil.png"}));
    assert!(abs.is_err(), "工作区外绝对路径必须被拒绝");
    // execute 内嵌 ExportStep 的 path 同样拦截（旁路封堵）
    let bypass = call(&mut engine, "execute", json!({"command": {
        "ExportStep": {"path": "/tmp/pvstudio-bypass.step"}}}));
    assert!(bypass.is_err(), "execute 内嵌 path 必须同样被白名单拦截");
    // 不叫 path 的写盘字段同样拦（穷举点名，不靠键名扫描；交付包 output_dir 由穷举单测覆盖）
    for cmd in [
        json!({"GenerateCappCard": {"output_md_path": "/tmp/pvstudio-bypass.md"}}),
        json!({"SaveDocument": {"path": "/tmp/pvstudio-bypass.pvdoc"}}),
        json!({"ExportNozzleDataCsv": {"path": "/tmp/pvstudio-bypass.csv"}}),
    ] {
        let r = call(&mut engine, "execute", json!({"command": cmd}));
        let msg = r.err().unwrap_or_default();
        assert!(msg.contains("白名单") || msg.contains("工作区"), "写盘字段须被白名单拦截：{msg}");
    }
    // 工作区内的相对路径放行（以只读命令验证：白名单通过后失败原因不得是越界）
    let inside = call(&mut engine, "execute", json!({"command": {"LoadDocument": {"path": "Cargo.toml"}}}));
    let msg = inside.err().unwrap_or_default();
    assert!(!(msg.contains("白名单") || msg.contains("工作区")), "界内路径不得被白名单误拒：{msg}");
}

/// 规格构建闭环：build_from_spec 收敛后 extract_spec 可取回、selfcheck converged
#[test]
fn build_extract_selfcheck_round_trip() -> Result<(), String> {
    let mut engine = pv_engine::PvEngine::new();
    let built = call(&mut engine, "build_from_spec", json!({"spec_json": valid_spec_json()}))?;
    assert_eq!(built["converged"], json!(true), "构建自检应收敛: {built}");
    let extracted = call(&mut engine, "extract_spec", json!({}))?;
    assert_eq!(extracted["kind"], json!("HorizontalVessel"));
    assert!(
        (extracted["shell"]["di_mm"]["value"].as_f64().unwrap_or(0.0) - 1600.0).abs() < 1.0,
        "反提主壳体内径应回读 1600"
    );
    let check = call(&mut engine, "selfcheck", json!({"spec_json": valid_spec_json()}))?;
    assert_eq!(check["converged"], json!(true), "自检应收敛: {check}");
    Ok(())
}

/// DesignSpec JSON Schema 导出（宿主 Agent 消费）
#[test]
fn export_designspec_schema_returns_schema() -> Result<(), String> {
    let mut engine = pv_engine::PvEngine::new();
    let schema = call(&mut engine, "export_designspec_schema", json!({}))?;
    assert!(schema.get("$schema").is_some() || schema.get("properties").is_some(),
        "应输出 JSON Schema 结构: {schema}");
    Ok(())
}

/// inspect_tree 必须带节点 ID 清单（宿主构造 AttachToMain 需要）
#[test]
fn inspect_tree_lists_node_ids() -> Result<(), String> {
    let mut engine = pv_engine::PvEngine::new();
    call(&mut engine, "build_from_spec", json!({"spec_json": valid_spec_json()}))?;
    let tree = call(&mut engine, "inspect_tree", json!({}))?;
    let nodes = tree["nodes"]
        .as_array()
        .ok_or("inspect_tree 应输出 nodes 数组")?;
    assert!(!nodes.is_empty(), "节点清单非空");
    assert!(nodes[0].get("id").is_some(), "节点必须带 id");
    Ok(())
}
