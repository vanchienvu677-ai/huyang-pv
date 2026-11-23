## 改了什么 / 为什么

<!-- 一两句话说明改动内容与动机；关联审核发现或 TASK_BOARD 任务名 -->

## 影响范围

<!-- crate / 文件清单；跨 crate 变更注明分层方向（须符合 L0→L5 单向依赖） -->

## 自检四项（缺一不可，贴结论）

- [ ] `cargo check --workspace --all-targets` ——
- [ ] `cargo run -p xtask -- layers` ——
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` ——
- [ ] `cargo test --workspace` ——

## 沙盒声明

<!-- 无法本地运行 cargo 的工位（如 AI Studio 沙盒）必填：上述四项中哪些为"待本地验证"；本地全跑过则写"无" -->

## 审查请求

@审查方 请按冻结 diff 审查（`gh pr diff <编号>`），意见走 `gh pr review --comment` 留痕。
