# FaniLab 智能合约架构

> 本文档为简体中文版；英文原版见 [English](../../architecture/smart-contract-architecture.md)。

FaniLab 去中心化物流经济建立在 Stellar Soroban 网络之上，由一套模块化、安全且可升级的多合约架构驱动。

为了实现关注点分离，整个系统被拆分为 **6 个可部署的核心智能合约（Smart Contract），外加 1 个共享（不可部署的）库**。

## 1. `shared_types`（库）
存放整个平台共享的全部枚举、结构体和数据表示。
- `DeliveryStatus`（Pending、Active、InTransit、Delivered、Disputed、Cancelled）
- `EscrowState`（Locked、Holdback、Released、Refunded、Paused、Split）
- `CargoCategory`（Documents、Electronics、Perishables、Clothing、General）
- `FaniLabError` 枚举，包含授权与校验错误
- 核心结构体：`DeliveryRecord`、`EscrowRecord`、`CargoDescriptor`、`DeliveryMetadata`、`DriverProfile`、`UserProfile`、`ProtocolConfig`
- 事件结构体：`DeliveryCreatedEvent`、`EscrowFundedEvent`、`DriverAssignedEvent`、`DeliveryConfirmedEvent`、`EscrowReleasedEvent`、`DeliveryDisputedEvent`、`EscrowRefundedEvent`、`DisputeResolvedEvent`

## 2. `delivery_contract`
管理物流包裹的生命周期。
- **职责**：创建配送（delivery）、分配司机（driver）、运输途中状态更新，以及送达证明（Proof of Delivery，PoD）哈希。
- **交互对象**：`identity_reputation_contract`（用于校验司机等级）、`escrow_contract`（用于在配送完成后触发付款）。

## 3. `escrow_contract`
严格管理平台的资金安全。
- **职责**：锁定、释放和退还 Stellar 资产（XLM、USDC 等）。
- **交互对象**：`delivery_contract`（用于校验状态）、`dispute_resolution_contract`（用于冻结/罚没资金）、`settlement_contract`（用于跨境资金路由与换汇）。

## 4. `identity_reputation_contract`
管理司机（Driver）、车队（Fleet）和用户（User）档案。
- **职责**：跟踪声誉评分（SLA、成功配送次数、争议频率），这些评分会影响对高收益企业订单的访问权限。
- **交互对象**：`delivery_contract`（用于执行基于等级的订单接受规则）。

## 5. `fleet_management_contract`
为企业物流 SME 赋能。
- **职责**：允许企业注册车队、添加司机，并将 Escrow 付款直接路由到车队所有者的金库钱包（treasury wallet），而不是司机个人。
- **交互对象**：`escrow_contract`（用于重定向付款目的地）。

## 6. `dispute_resolution_contract`
处理货物损毁或包裹失窃等边缘情况。
- **职责**：当问题被提出时，针对特定配送冻结 `escrow_contract`。允许管理员/预言机（Admin/Oracle）罚没资金、强制退款或拆分资金。
- **交互对象**：`escrow_contract`（用于冻结/解冻资金）、`identity_reputation_contract`（用于惩罚在争议中败诉的司机）。

## 7. `settlement_contract`
处理跨境贸易逻辑。
- **职责**：与 Soroban AMM 交互，在 Escrow 释放时完成资产兑换。例如，寄件人锁定尼日利亚奈拉稳定币（NGNC），而司机更偏好 USDC。
- **交互对象**：`escrow_contract`（拦截付款，并在将资金发送给司机之前通过 DEX 完成兑换）。
