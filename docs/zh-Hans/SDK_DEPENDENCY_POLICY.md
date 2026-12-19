# TypeScript SDK 依赖策略

在 SDK 调用客户端完成迁移并针对更新的主版本验证通过之前，TypeScript SDK 会将 `@stellar/stellar-sdk` 保持在当前兼容的主版本上。因此，现有的 `^11.0.0` 版本范围是有意为之，而不是未经审查的过时锁定。

已提交的 `sdk/typescript/package-lock.json` 是 SDK 安装的再现性来源。Dependabot 每周监视 `/sdk/typescript`，可以同时更新清单中的版本范围和锁文件；在启用 SDK CI 覆盖之后，CI 应使用 `npm ci` 进行安装。
