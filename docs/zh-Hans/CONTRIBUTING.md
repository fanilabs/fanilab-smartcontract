# 贡献指南

感谢你有兴趣改进本项目。本文档介绍了如何报告问题、提出变更建议，以及如何让你的工作成功合并。

## 报告安全漏洞

**请不要针对安全漏洞开设公开的 issue。**

本项目使用 [GitHub 私密安全公告](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability)
作为报告安全问题的唯一受支持渠道：

1. 进入本仓库的 **Security**（安全）标签页。
2. 点击 **Report a vulnerability**（报告漏洞）以创建一份私密安全公告。
3. 填写受影响的版本以及你能够分享的任何复现细节。

GitHub 私密安全公告是唯一受支持的报告渠道；我们没有单独的邮箱或聊天渠道用于接收安全报告。如果你不确定某个问题是否属于漏洞，也请照常私下提交，我们会进行分诊处理。

### 你可以预期什么

- **确认收悉：** 我们力求在数个工作日内确认新提交的安全公告。
- **分诊处理：** 我们会尽快对报告进行审查并确认（或驳回）；复杂的报告可能需要更长时间。
- **进展更新：** 我们会在公告的讨论串中回复。如果你迟迟未收到回应并想跟进，请在该公告下添加评论，而不要开设公开 issue。

在修复方案发布并完成协同披露之前，请将技术细节保留在私密公告内，不要外泄。

## 报告 Bug 与提出功能请求

对于非安全性问题，请开设一个 GitHub issue，清晰描述问题、复现步骤，以及预期行为与实际行为的差异。

## 提出变更

1. Fork 本仓库并创建一个专题分支。
2. 保持变更内容聚焦；避免在同一个 pull request 中加入无关的重构。
3. 在 pull request 正文中说明变更动机与具体内容。
4. 在请求评审之前，请确保现有测试与检查均已通过。

## 最低支持 Rust 版本（MSRV）

工作区通过根目录 `Cargo.toml` 中的 `rust-version` 字段声明了所支持的最低 Rust 版本（MSRV）。工作区内的所有 crate 都继承该数值，因此最低编译器版本约束仅在一处定义。

- **CI 强制执行：** CI 工作流会使用固定的工具链检查 MSRV，因此任何静默提高所需编译器版本的依赖更新都会导致构建失败，而不会被悄悄合并。
- **提高 MSRV：** 提高最低版本是一项需要审慎对待、经过评审的变更。请开设一个专门的 pull request，仅用于提升 `rust-version`（以及任何因此而需要的依赖变更），获得维护者批准，并在变更日志中说明新的最低版本及提升原因。不要将 MSRV 的提升与无关的功能或重构 PR 混在一起提交。

## Cargo 发布策略

本仓库是一个基于路径依赖构建的 WASM 工作区。各合约 crate 及 `shared_types` 均为**仅限内部使用**，并在其清单文件中标记为 `publish = false`。它们不会被发布到 crates.io。

发布版本会通过 `.github/workflows/release.yml` 发布已编译的 WASM 二进制文件。如果你新增了一个 crate，除非经过明确且经评审的决定要将其发布，否则请将其保持为内部使用（`publish = false`）；若确实要发布，该 crate 必须携带所需的可发布元数据以及版本化的依赖策略。

## 本地 Lint 工作流

`make lint` 会运行与 CI 相同的目标/特性组合：一次主机端 clippy 检查，以及一次 `wasm32v1-none` 的 clippy 检查。仅在本地通过其中一项检查，并不能保证 CI 一定会通过，因此在提交 pull request 之前请运行完整命令。

在首次运行 WASM lint 检查之前，请先安装对应的目标：

```sh
rustup target add wasm32v1-none
```

Unix 版（`Makefile`）与 Windows 版（`Makefile.windows`）的 lint 目标会调用相同的检查，以确保各平台行为保持一致。

## 问题咨询

如果本文档中有任何不清楚的地方，欢迎开设一个普通 issue，维护者会为你提供帮助。
