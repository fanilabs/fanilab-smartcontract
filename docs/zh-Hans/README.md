# FaniLab-SmartContract 📦🔗

> **FaniLab** 是一个由区块链驱动的物流与托管配送平台，旨在连接需要运输货物的个人与企业，以及可用的运输服务提供方。本仓库包含为该物流平台提供区块链托管系统支持的 Stellar Soroban 智能合约。

---

## 📖 目录
- [项目概述](#-项目概述)
- [核心问题](#-核心问题)
- [解决方案](#-解决方案)
- [工作原理（托管支付模式）](#-工作原理托管支付模式)
- [普惠金融优势](#-普惠金融优势)
- [目标市场](#-目标市场)
- [收入模式](#-收入模式)
- [智能合约架构](#-智能合约架构)
- [技术栈](#-技术栈)
- [平台功能](#-平台功能)
- [开发阶段](#-开发阶段)
- [仓库结构](#-仓库结构)
- [安装说明](#-安装说明)
- [合约部署说明](#-合约部署说明)
- [环境变量](#-环境变量)
- [CI/CD 流水线](#-cicd-流水线)
- [贡献指南](#-贡献指南)
- [许可证](#-许可证)

---

## 🌍 项目概述

FaniLab 由三个主要仓库组成：
1. **FaniLab-Frontend**：技术栈为 Next.js + TypeScript + TailwindCSS
2. **FaniLab-Backend**：技术栈为 Node.js + Express.js + TypeScript + MongoDB
3. **FaniLab-SmartContract**（*本仓库*）：技术栈为 Stellar Soroban + Rust

本智能合约仓库为该物流平台所使用的**区块链托管系统**提供支持。

## ⚠️ 核心问题

传统物流与配送网络常常面临以下问题：
- 发件人与独立配送司机之间缺乏信任。
- 司机需承担高额手续费，且结算存在延迟。
- 现有运输资产的利用效率低下。
- 小型运营商难以进入全球性或跨境的物流经济体系。

## 💡 解决方案

FaniLab 通过让现有运输资产能够安全地参与配送业务，打造了一个**共享的去中心化物流经济体系**。运输服务提供方包括：
- 摩托车配送骑手
- 快递代理
- 货车司机
- 卡车运营商
- 独立运输业主

借助**区块链托管智能合约**，FaniLab 为发件人和配送方提供双重保障，确保货物得到安全运输，并在配送确认后即时完成付款结算。

## 🔄 工作原理（托管支付模式）

FaniLab 通过以下工作流程确保**无需信任的物流交易**：

1. **客户创建配送请求**：发件人发起一笔配送订单。
2. **付款被锁定在托管账户中**：智能合约安全地保管该笔付款。
3. **司机接单**：有司机被指派执行该任务。
4. **货物被运输**：司机完成物流运输流程。
5. **收件人确认收货**：收件人核实货物已送达。
6. **托管合约向司机释放付款**：在 Stellar 网络上即时完成结算。

## 🤝 普惠金融优势

该平台致力于赋能个人与小微企业，使以下群体能够：
- **独立配送司机**
- **小型物流企业**
- **乡村运输运营商**
- **跨境商户**

无缝参与由 Stellar 区块链驱动的全球物流经济体系。

## 🎯 目标市场

我们的主要目标受众包括：
- 非洲物流网络
- 中小企业商户
- 电商卖家
- 快递初创企业
- 运输行业协会
- 跨境贸易运营商

## 💰 收入模式

FaniLab 通过以下渠道产生收入：
- 托管服务费
- 配送佣金
- 跨境结算费
- 企业物流集成服务
- 高级物流分析服务

## 🏗️ 智能合约架构

FaniLab 智能合约是无需信任物流协议的核心支柱。它们负责：
- 锁定托管付款
- 释放托管付款
- 配送验证
- 交易结算
- 配送状态校验
- 链上物流元数据

### 功能需求

该合约架构支持：
- **创建托管**：在创建配送订单时锁定付款。
- **司机接单**：司机接受配送任务指派。
- **确认配送**：收件人确认包裹已送达。
- **释放托管**：确认后向司机释放付款。
- **纠纷处理**：托管账户可因纠纷解决流程而被暂停。

### 事件发布
合约会发布关键事件，供链下索引使用：
- `delivery_created`
- `escrow_funded`
- `driver_assigned`
- `delivery_confirmed`
- `escrow_released`

## 🛠️ 技术栈

- **Stellar 区块链**
- **Soroban 智能合约**
- **Rust**
- **Soroban SDK**
- **Stellar CLI**
- **Soroban CLI**
- **WASM 智能合约编译**

## ✨ 平台功能

- 去中心化托管管理
- 司机即时结算
- 可验证的配送状态
- 不可篡改的物流元数据
- 无需信任的纠纷解决机制

## 🚀 开发阶段

### 第一阶段 — 托管 MVP 智能合约
**重点：** 支持基于托管的配送付款的最小化智能合约。
- 锁定托管付款
- 配送 ID 注册
- 托管存储状态
- 付款释放机制

### 第二阶段 — 物流智能合约扩展
**重点：** 更完善的追踪与运单元数据。
- 司机指派追踪
- 配送状态更新
- 配送确认事件
- 运单元数据存储

### 第三阶段 — 完整的区块链物流协议
**重点：** 去中心化治理与跨境能力。
- 纠纷解决机制
- 司机信誉评分
- 去中心化配送验证
- 跨境付款结算

## 📂 仓库结构

```text
fanilab-smartcontract/
├── contracts/
│   ├── escrow_contract/
│   │   ├── lib.rs
│   │   └── Cargo.toml
│   ├── delivery_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── dispute_resolution_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── fleet_management_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── identity_reputation_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── settlement_contract/
│   │   ├── src/
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   └── shared_types/
│       ├── lib.rs
│       └── Cargo.toml
├── docs/
│   ├── architecture/
│   │   ├── smart-contract-architecture.md
│   │   └── event-system.md
│   ├── contract-design/
│   │   └── escrow-design.md
│   ├── protocol/
│   │   └── delivery-protocol.md
│   ├── API.md
│   ├── DEPLOYMENT.md
│   ├── GOVERNANCE.md
│   ├── SECURITY_AUDIT.md
│   ├── TESTING.md
│   └── ARCHITECTURE_DECISION_RECORDS.md
├── scripts/
│   ├── deploy-all-contracts.sh
│   ├── initialize-all-contracts.sh
│   ├── deploy-contract.sh
│   └── initialize-contract.sh
├── sdk/
│   └── typescript/
├── .github/
│   ├── workflows/
│   │   ├── ci.yml
│   │   ├── release.yml
│   │   ├── security-audit.yml
│   │   └── deploy-testnet.yml
│   ├── ISSUE_TEMPLATE/
│   └── PULL_REQUEST_TEMPLATE.md
├── Cargo.toml
├── Cargo.lock
├── Makefile
├── .env.example
├── README.md
├── LICENSE
├── CONTRIBUTING.md
└── SECURITY.md
```

## ⚙️ 安装说明

1. **安装 Rust 及标准工具：**

   工作区通过 `Cargo.toml` 中的 `rust-version` 字段声明了所支持的最低 Rust 版本（MSRV）。请使用该版本或更高版本的工具链（确切版本号见 `rust-toolchain.toml` / `Cargo.toml`）；CI 会通过专门的 MSRV 检查任务强制执行这一要求。

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   rustup target add wasm32v1-none
   ```

   > **注意：** `wasm32v1-none` 不仅用于构建，本地的 lint 命令（`make lint`）同样需要它——该命令会运行与 CI 相同的主机端和 WASM 端 clippy 检查。请在本地运行 lint 之前先安装该目标。

2. **安装 Stellar CLI：**
   ```bash
   cargo install --locked stellar-cli
   ```

3. **克隆仓库：**
   ```bash
   git clone https://github.com/your-org/FaniLab-SmartContract.git
   cd FaniLab-SmartContract
   ```

4. **构建合约：**

   **对于 Linux / macOS 用户（使用 Make）：**

   构建所有合约：
   ```bash
   make build
   ```

   构建指定合约：
   ```bash
   make build-escrow
   make build-delivery
   make build-dispute
   ```

   运行测试：
   ```bash
   make test
   ```

   **对于 Windows 用户（或未安装 Make 的用户）：**

   你可以直接从根目录运行底层的 `cargo` 命令：

   构建所有合约：
   ```bash
   cargo build --target wasm32v1-none --release
   ```

   构建指定合约：
   ```bash
   cargo build -p escrow_contract --target wasm32v1-none --release
   cargo build -p delivery_contract --target wasm32v1-none --release
   cargo build -p dispute_resolution_contract --target wasm32v1-none --release
   ```

   运行测试：
   ```bash
   cargo test
   ```

## 🚢 合约部署说明

1. **配置你的 Stellar 网络身份：**
   ```bash
   stellar keys generate deployer
   ```

2. **在测试网上为该身份充值：**
   ```bash
   stellar keys fund deployer --network testnet
   ```

3. **部署托管（Escrow）合约：**
   ```bash
   ./scripts/deploy-contract.sh escrow_contract
   ```

4. **初始化合约：**
   ```bash
   ./scripts/initialize-contract.sh escrow_contract
   ```

## 🔑 环境变量

将 `.env.example` 文件复制为 `.env`，并填写相应的变量：

```env
STELLAR_NETWORK=testnet
SOROBAN_RPC_URL=https://soroban-testnet.stellar.org
CONTRACT_DEPLOYER_KEY=S...
NETWORK_PASSPHRASE="Test SDF Network ; September 2015"
```

## 🔄 CI/CD 流水线

本项目使用 GitHub Actions 进行 CI/CD。流水线 `.github/workflows/ci.yml` 被配置为自动执行以下任务：
- 运行 Rust 代码格式检查（`cargo fmt`）。
- 针对主机端与 `wasm32v1-none` 目标运行 Rust lint 检查（`cargo clippy`），与本地的 `make lint` 命令保持一致。
- 检查 `Cargo.toml` 中声明的最低支持 Rust 版本（MSRV）。
- 校验 Cargo 发布策略（仅限内部使用的 crate 会被标记为 `publish = false`）。
- 编译 Soroban 合约。
- 校验 WASM 构建产物。
- 执行所有单元测试与集成测试。

### 构建策略

- **最低支持 Rust 版本（MSRV）：** 在工作区及各 crate 的清单文件中一致声明，并由 CI 任务强制执行。提高 MSRV 需要经过评审，并在 pull request 中说明理由。
- **发布策略：** 各合约 crate 及 `shared_types` 均为**仅限内部使用**，不会发布到任何注册表（`publish = false`）。发布版本通过 `.github/workflows/release.yml` 发布二进制文件，而非发布 crate。
- **安全审计：** `cargo-audit` 由 `.github/workflows/security-audit.yml` 负责，按其自身计划以及在 pull request 上运行。`ci.yml` 不会重复执行该审计。

## 📊 项目状态

![CI Status](https://github.com/fanilabs/fanilab-smartcontract/workflows/Rust%20CI/badge.svg)
![Security Audit](https://github.com/fanilabs/fanilab-smartcontract/workflows/Security%20Audit/badge.svg)
[![codecov](https://codecov.io/gh/fanilabs/fanilab-smartcontract/branch/main/graph/badge.svg)](https://codecov.io/gh/fanilabs/fanilab-smartcontract)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

- **当前版本**：0.2.0
- **审计状态**：待定
- **测试覆盖率**：> 80%
- **网络**：测试网（主网即将上线）

## 📚 文档

- [API 参考文档](API.md)
- [部署指南](../DEPLOYMENT.md)
- [安全审计清单](../SECURITY_AUDIT.md)
- [测试指南](../TESTING.md)
- [治理模型](../GOVERNANCE.md)
- [架构决策记录](../ARCHITECTURE_DECISION_RECORDS.md)

## 🤝 贡献指南

关于我们的行为准则以及向我们提交 pull request 的流程细节，请参阅 [CONTRIBUTING.md](CONTRIBUTING.md) 文件。

## 🔒 安全

安全是我们的首要任务。关于我们的安全策略与漏洞报告流程，请参阅 [SECURITY.md](../../SECURITY.md)。

**漏洞赏金计划**：对于重大安全问题的发现，我们提供最高 50,000 美元的奖励。

## 📜 许可证

本项目基于 MIT 许可证授权——详情请参阅 `LICENSE` 文件。

## 🌟 致谢

- 感谢 Stellar Development Foundation 提供 Soroban
- 感谢 Rust 与 Stellar 社区
- 感谢所有贡献者与支持者

## 📞 联系方式与社区

- **官网**：https://fanilab.com
- **邮箱**：contact@fanilab.com
- **Twitter**：[@FaniLabHQ](https://twitter.com/FaniLabHQ)
- **Discord**：[加入我们的社区](https://discord.gg/fanilab)
- **GitHub**：[FaniLab 组织主页](https://github.com/fanilabs)

---

由 FaniLab 团队用 ❤️ 构建 | 基于 Stellar Soroban 构建

## 交接说明

<!-- handsoff-issue-432 -->
- #432：`escrow_contract` 对 `DataKey::TotalLocked` 的持久化存储变更缺少 `extend_ttl` 调用，导致追踪数据被静默过期

<!-- handsoff-issue-433 -->
- #433：`escrow_contract` 对 `DataKey::EscrowIndex` 和 `DataKey::EscrowIndexLen` 的持久化存储变更缺少 `extend_ttl` 调用，导致查询历史被静默截断

<!-- handsoff-issue-434 -->
- #434：`delivery_contract` 对 `DataKey::DeliveryIndex` 和 `DataKey::DeliveryIndexLen` 的持久化存储变更缺少 `extend_ttl` 调用，导致查询历史被静默截断

<!-- handsoff-issue-435 -->
- #435：`fleet_management_contract` 对 `DataKey::FleetCounter` 的持久化存储变更缺少 `extend_ttl` 调用，一旦过期将永久性地破坏车队创建功能

<!-- handsoff-issue-566 -->
- #566：纠纷：为存在争议的纠纷裁决结果实现申诉宽限期

<!-- handsoff-issue-567 -->
- #567：纠纷：在 DisputeCase 记录中记录纠纷解决原因代码

<!-- handsoff-issue-568 -->
- #568：纠纷：延长纠纷解决流程中证据条目的存储 TTL

<!-- handsoff-issue-569 -->
- #569：纠纷：在超出允许窗口期后，限制对已配送完成的配送发起纠纷

<!-- handsoff-issue-739 -->
- #739：为客户端解码器测试添加真实的 ScVal 测试数据
