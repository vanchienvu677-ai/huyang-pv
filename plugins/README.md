# PVStudio 插件开发指南 (`plugins/`)

PVStudio 采用**双轨插件架构**（零 `unsafe`、跨语言、崩溃隔离），启动时自动扫描本目录下所有 `<插件目录>/plugin.json` 并挂载到顶部「插件」菜单。

## 1. 子进程命令插件 (`kind: "command"`)

可使用 Python / Rust / Go / Node.js 等任意语言编写，适合对接 ERP/氚云、定制 Excel/Word 标书、SW6 格式转换或 AI 审图。

- **输入 (`stdin` JSON)**：
  ```json
  {
    "schema_version": 1,
    "output_dir": "output",
    "doc": { "...完整 PvDocument JSON..." }
  }
  ```
- **输出 (`stdout` JSON)**：
  ```json
  {
    "status_message": "状态栏提示文案",
    "commands": [],
    "exported_files": ["output/xxx.csv"]
  }
  ```
  其中 `commands` 支持返回任意标准 `EngineCommand` JSON，主程序会通过统一命令总线执行并自动纳入 Undo/Redo。

示例见 `plugins/example_bom_audit/`。

## 2. 厂内单价数据规则包 (`kind: "pricing_profile"`)

只需放置 `plugin.json` 与对应的 `PricingProfile` JSON 文件即可一键切换不同工厂的单价与费率模板：

```json
{
  "id": "factory.q4_pricing",
  "name": "某厂 2026Q4 报价单价表",
  "version": "1.0.0",
  "description": "一键加载厂内单价并重算 14 列报价",
  "kind": "pricing_profile",
  "data_file": "pricing_profile.json"
}
```
