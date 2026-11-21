# HuyangPV AI 会话核心规则

完整守则见 [GEMINI.md](GEMINI.md)，以下是不可违反的核心：

1. **并行开发**：写前先看 `git status`/`git log`，别人进行中的改动不碰、不 stage、不替人提交
2. **禁止 `--no-verify`**：pre-commit 钩子强制 cargo check + 分层门禁，绕过需用户明确要求
3. **中文 Conventional Commits**：`type(scope): 动宾短语≤50字`
4. **L0~L5 单向分层**：新 crate 注册进 `xtask/src/main.rs`；`unsafe`/`unwrap`/`expect`/`panic` 全线禁止
5. **标准件数据必须可溯源**：无官方原文的数值不得编造，留 TODO
6. **UI 1:1 复刻 GHPV V2.1 亮色浅蓝**；**不做 FRP/玻璃钢设备**
