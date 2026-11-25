# PVStudio 服务端 API 与 CLI / MCP 接口契约

本文档以 `apps/pv-server/src/` 与 `apps/pv-cli/src/` 现网代码为准，说明无头协同 HTTP 服务、命令行批处理及 JSON-RPC 2.0 MCP Server 的调用方式与安全边界。

---

## 一、`pv-server` 无头协同 REST API

`apps/pv-server` 零 GUI/GPU 依赖，可在无显卡 Linux 容器直接编译运行。内部采用三层解耦：`main.rs`（传输宿主与并发控制）、`http.rs`（HTTP/1.1 编解码与常量时间鉴权）、`routes.rs`（基于 `pv_storage::ProjectRepository` 抽象的路由分发）。

### 1. 启动参数与安全限制

```bash
cargo run --release -p pv-server -- \
  --bind 127.0.0.1:8080 \
  --data-dir output/server_data \
  --max-conns 32 \
  --auth-token "<your-secret-token>"
```

| 参数 / 环境变量 | 默认值 | 说明 |
|---|---|---|
| `--bind <addr:port>` | `127.0.0.1:8080` | 监听地址；监听非回环地址且未配置令牌时**拒绝启动**（防公网无鉴权暴露，回环地址无令牌放行供本地调试） |
| `--data-dir <path>` | `output/server_data` | `WorkspaceStore` 原子 JSON 存储目录 |
| `--max-conns <n>` | `32`（范围 `1..=256`） | 有界并发连接上限，超载直接返回 `503 Service Unavailable` |
| `--auth-token <token>` / `PVSTUDIO_SERVER_TOKEN` | 未启用 | 启用后除 `GET /health` 与根路由 `GET /`（公开服务介绍页）外所有接口均强制校验 `Authorization: Bearer <token>`（常量时间比对，失败返回 `401`） |

**传输层保护参数**：单连接读超时 `10s`（距上次收到字节）、单条连接总时长上限 `60s`（先到者断，防 Slowloris 慢连接占满并发槽位）、写超时 `30s`；HTTP 请求头上限 `16 KiB`、请求体上限 `2 MiB`（超限返回 `413`）；`POST .../workshop-log` 经进程内写锁串行化防并发写冲突。

### 2. 路由清单

`{id}` 优先从 `--data-dir` 加载已存项目；未命中时回退至内置预置键：`3e128`、`e205`、`aes`（或 `floating`）、`y101`（或 `spray_tower`）、`v1101`、`tank`、`sphere`、`silo`、`wound`。

| 方法 | 路径 | 说明 | 返回类型 |
|---|---|---|---|
| `GET` | `/health` | 健康检查（免鉴权），返回服务版本与已存项目数 | `application/json` |
| `GET` | `/api/v1/commands` | 返回 `PvEngine::registered_commands()` 全部注册命令元数据 | `application/json` |
| `GET` | `/api/v1/projects` | 列出内置预置键与已存项目清单 | `application/json` |
| `GET` | `/api/v1/projects/{id}/summary` | 返回整机三态重量、重心、管束实例数、TSG 21 划类、干涉数与完工进度 | `application/json` |
| `POST` | `/api/v1/projects/{id}/quote` | 执行 14 列成本报价（可选请求体传入 `PricingProfile` JSON 覆盖默认单价） | `application/json` |
| `POST` | `/api/v1/projects/{id}/workshop-log` | 追加车间报工流水（字段：`node_id`, `node_name`, `stage`, `operator`, `heat_no`, `remark`） | `application/json` |
| `GET` | `/api/v1/projects/{id}/workshop-logs` | 查询指定项目的全部车间报工记录 | `application/json` |
| `GET` | `/api/v1/projects/{id}/capp` | 生成规则驱动 CAPP 制造工艺过程卡 | `application/json` |
| `GET` | `/api/v1/projects/{id}/export/step` | 导出 STEP AP214（支持 `?mode=piping` 精简配管模式，默认装配体复用模式） | `application/step` |
| `GET` | `/api/v1/projects/{id}/export/dxf` | 导出 AutoCAD R12 (`AC1009`) 2D 工程施工图 | `application/dxf` |
| `GET` | `/api/v1/projects/{id}/export/fea` | 导出 ABAQUS `.inp` 有限元输入文件 | `text/plain` |
| `GET` | `/api/v1/projects/{id}/export/pdms` | 导出 PDMS/E3D `.mac` 宏文件 | `text/plain` |
| `GET` | `/api/v1/projects/{id}/preview.png` | 调用纯 Rust CPU 软光栅化器渲染 320×240 无头 PNG 预览图 | `image/png` |

---

## 二、`pv-cli` 命令行流水线

```bash
pv-cli inspect [--preset <key> | --file <doc.pvdoc> | <path>] [--warnings <n>]
pv-cli quote [--preset <key>] [--profile <pricing.json>]
pv-cli capp [--out <capp.md>] [--preset <key>]
pv-cli export-step --out <out.stp> [--mode piping|instanced|expanded] [--preset <key>]
pv-cli export-dxf --out <out.dxf> [--preset <key>]
pv-cli export-fea --out <out.inp> [--preset <key>]
pv-cli export-pdms --out <out.mac> [--preset <key>]
pv-cli screenshot --out <out.png> [--width 800] [--height 600] [--preset <key>]
pv-cli ai-bench run [--dir ai-bench/cases] [--mode template|spec-dir] [--out <result.json>]
pv-cli mcp [--preset <key> | --file <doc.pvdoc>]
```

> 传入 `.ghpv` 文件执行 `pv-cli inspect` 时，会自动附加 `ghpv_import_audit` 只读导入审计统计（默认抽样 20 条，可通过 `--warnings <n>` 调整）。

---

## 三、`pv-cli mcp`（JSON-RPC 2.0 over stdio）

### 1. 协议与工作区路径安全

- **协议版本**：`2024-11-05`，服务名 `pvstudio-mcp`，支持 `initialize`、`tools/list`、`tools/call`。
- **路径白名单隔离**：所有落盘与读取路径（包含 `execute` 内嵌 `EngineCommand` 及 `BatchTransaction` 子命令的穷举路径字段）必须落在 `PVSTUDIO_WORKSPACE`（未设置时为进程当前工作目录）以内。
- **防符号链接逃逸**：路径校验不仅拒绝 `..` 越界与根外绝对路径，还会对尚不存在目标文件的最深已存在祖先执行 `canonicalize`，彻底阻断“根内符号链接 → 根外目录”越权写入。

### 2. MCP 工具清单（共 17 项）

| 工具名 | 必填参数 | 功能说明 |
|---|---|---|
| `list_commands` | — | 列出引擎注册的全部 `EngineCommand` 元数据 |
| `inspect_tree` | — | 查询当前文档装配树、三态重量、重心、实例数与 TSG 21 划类 |
| `check_clash` | — | 输出三维硬碰撞与 50mm 安全净距告警 |
| `compute_quote` | — | 执行 14 列成本报价（可选 `profile` 覆盖对象） |
| `export_step` | `path` | 导出 STEP AP214（可选 `mode`: `piping_simplified` / `assembly_instanced` / `full_expanded`） |
| `export_dxf` | `path` | 导出 AC1009 2D 施工图 DXF（可选 `include_unfold`） |
| `export_fabrication_dxf` | `path` | 导出独立车间制造排板与开孔下料 DXF（可选 `plate_width_mm`、`min_long_seam_stagger_mm`） |
| `screenshot` | `path` | 无头 CPU 软光栅化渲染 PNG 预览图（可选 `width`/`height`，范围 `64..=4096`） |
| `build_from_spec` | `spec_json` | 按 `DesignSpec` 构建设备并返回差异/DRC/不变量自检报告 |
| `extract_spec` | — | 从当前激活文档反提 `DesignSpec` |
| `selfcheck` | `spec_json` | 对当前文档按给定 `DesignSpec` 执行自检（不重建） |
| `export_designspec_schema` | — | 导出 `DesignSpec` 的 JSON Schema |
| `plan_from_template` | — | 确定性模板规划器：由自然语言 `nl` 或 `csv` 生成 `DesignSpec` |
| `list_templates` | — | 列出本地参考底模库（空库自动由内置预置播种） |
| `save_template` | — | 将当前激活文档保存为参数化参考底模（可选 `name`） |
| `record_correction` | `field_path`, `suggested`, `confirmed` | 记录规划建议值的用户修正至本地 `corrections.jsonl` |
| `execute` | `command` | 分派强类型 `EngineCommand` JSON 执行建模、切换模板、报工或导出 |


## 批量建模与偏差统计扩展接口

### REST API
- `POST /api/v1/batch-build`：接收 `{ "csv": "<设备一览表>", "specs": [...], "save_to_repo": true }`（单次上限 100 台），调用 `pv-engine::batch_build` 批量建模并可选入库，返回 `report` 与 `saved_project_ids`。

### CLI 命令
- `pv-cli batch-build --input <list.xlsx|list.csv|dir> --out-dir <dir> [--export-dxf] [--export-step]`：无头批量建机并输出 `.pvdoc`、可选 DXF/STEP 与 `batch_summary.csv` / `batch_summary.json`。
- `pv-cli ai-failures [--file output/ai_failures.jsonl] [--out <summary.json>]`：聚合分析桌面端与文件摄入沉淀的脱敏偏差日志，输出高频根因排行与近期样本。
