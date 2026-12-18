# 部署

本文档描述了如何部署该项目，以及初始化脚本如何解析其配置。

## 配置文件

初始化脚本（`scripts/initialize-contract.sh` 以及任何配套的初始化脚本）从 `.env` 文件
加载环境配置。默认情况下，它们使用位于仓库根目录的 `.env`。

### 提供外部配置文件

你可以让脚本指向一个外部提供的配置文件，而不是使用仓库自带的 `.env`。这对于隔离环境、
CI 运行器，或保存在检出目录之外的按环境配置非常有用。

可以通过以下两种方式之一提供路径：

- **命令行参数：** `--config <path>`（也接受 `--config=<path>`）
- **环境变量：** `CONFIG_FILE=<path>`

# 2. Notify stakeholders
# 3. Investigate issue
# 4. Deploy fix or restore from backup
```

### 合约升级
```bash
# Via flag
./scripts/initialize-contract.sh --config "/path/with spaces/my.env"

# Via environment variable
CONFIG_FILE="/path/with spaces/my.env" ./scripts/initialize-contract.sh
```

### 优先级

配置路径的解析遵循以下顺序（优先级从高到低）：

1. 显式的 `--config` 命令行参数
2. `CONFIG_FILE` 环境变量
3. 仓库默认的 `.env`（位于仓库根目录）

如果没有提供显式路径，脚本会保留其原有行为，使用仓库自带的 `.env`。所有路径引用都已加
引号，因此支持包含空格的路径。

## 部署产物保留

`.github/workflows/deploy-testnet.yml` 工作流会将部署输出（`contract-ids-*.json` 文件
以及任何部署回执）上传为工作流产物。上传步骤设置了明确的 `retention-days`，以便部署记
录的保留时长与运营恢复所需的时间范围保持一致，而不是沿用仓库的默认保留期。

### 保留期限

- 该工作流以 `retention-days: 90` 上传部署记录。
- 这是在 `.github/workflows/deploy-testnet.yml` 的产物上传步骤中配置的值。如果你更改了
  该值，请在同一次变更中一并更新本文档，以保持所记录的策略准确无误。

### GitHub 的保留是有上限的

GitHub 的产物保留受仓库/套餐上限的约束，保留期一到，产物就会被自动删除。该部署产物是
该工作流唯一保存的部署输出，因此仅依赖 GitHub 本身，就存在按照与你的恢复需求无关的时
间表丢失合约 ID 和部署证据的风险。

### 归档到超出 GitHub 保留期的存储

运营方必须在 GitHub 保留期到期**之前**，将部署记录归档到持久化存储中。建议采用以下方
式：

- 将下载的 `contract-ids-*.json`（以及任何部署回执）复制到团队管理的内部对象存储或存储
  桶中。
- 将记录作为发布资产附加到对应已部署版本的 GitHub Release 中，这样就能独立于工作流产物
  的过期时间而被保留。
- 将归档位置（存储桶路径或 Release URL）记录在部署日志或运行手册中，以便在事件恢复期间
  能够找到它。

部署完成后应及时下载产物，并将归档作为部署检查清单的一部分来执行。

### 让签名凭据远离日志和产物

日志和产物内容绝不能包含签名凭据。部署方密钥只通过标准输入传递给 `stellar keys add`；
它永远不会被写入工作区、回显到日志，或包含在上传的产物中。归档部署记录时，请核实归档文
件只包含合约 ID 和部署证据，而不包含密钥或凭据。
