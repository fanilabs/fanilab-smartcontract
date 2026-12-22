# 错误代码参考

FaniLab 工作区中每个 `#[contracterror]` 枚举的权威、单一真实来源参考文档。`docs/API.md`
的"按合约分类的错误代码"部分链接到本文档，而不是另外维护一份副本——当某个错误变体被
新增、移除或重新编号时，更新本文件，两份文档就能保持一致。

## 本文件存在的原因

一个原始的 Soroban 错误只携带一个数字代码：`Error(Contract, #N)`。这个数字的含义完全取
决于*是哪个合约*抛出了它——每个合约都定义了自己的、从 `1` 开始编号的 `#[contracterror]`
枚举，因此相同的代码在不同合约中可能代表不同的含义。处理来自多合约调用链（例如
`delivery_contract` 调用 `escrow_contract`，`escrow_contract` 又调用
`identity_reputation_contract`）错误的集成方，需要知道应该对照哪个合约的枚举来查找该代
码。本文件列出了工作区中的每一个枚举，这样任何 `(contract, code)` 配对都可以在同一个地
方得到解析。

有两个合约——`dispute_resolution_contract` 和 `identity_reputation_contract`——不定义本
地错误枚举，只抛出下面的共享 `FaniLabError`。

## `FaniLabError` —— 所有六个合约共享（`shared_types`）

| 代码 | 变体 | 含义 |
|------|---------|---------|
| 1 | `Unauthorized` | 调用方无权执行所请求的操作。 |
| 2 | `AlreadyInitialized` | 合约或协议状态已经完成初始化。 |
| 3 | `NotInitialized` | 合约或协议状态尚未初始化。 |
| 4 | `DeliveryNotFound` | 找不到配送记录或相关的托管条目。 |
| 5 | `InvalidState` | 所请求的操作对当前协议状态无效。 |
| 6 | `InsufficientFunds` | 合约余额不足，无法完成所请求的转账。 |
| 8 | `DuplicateDelivery` | 该配送标识符在协议存储中已经存在。 |
| 9 | `ProviderNotFound` | 找不到服务提供方或司机记录。 |
| 11 | `ProtocolPaused` | 协议已暂停，资金转移操作已被停止。 |
| 12 | `LimitExceeded` | 所请求的操作将超出固定的容量/增长限制（例如
`dispute_resolution_contract::add_evidence_hash`，当调用方已经为该纠纷提交了每方上限 20
个证据哈希时——该上限是按提交方分别强制执行的，因此三个配送相关方最多累计可提交
`3 × 20` 个哈希）。 |
| 13 | `TimelockNotElapsed` | 在延迟期尚未结束前，尝试执行了需要时间锁的操作。 |

注意：代码 `7` 和 `10` 是先前移除变体后故意留下的空缺——它们没有被保留用于任何用途，不
应被理解为"无错误"。

## `EscrowError` —— `escrow_contract`

| 代码 | 变体 | 含义 |
|------|---------|---------|
| 5 | `InvalidFee` | 所请求的平台费用超过了配置的最大值。 |
| 6 | `InvalidToken` | 代币与协议配置的代币不匹配。 |
| 7 | `InvalidAmount` | 托管金额不是正数。 |
| 8 | `NoPendingSettlementChange` | 调用 `confirm_settlement_contract` 时没有待处理的提
案。 |
| 10 | `InvalidDriver` | 司机地址与发送方或接收方地址相同，这在创建托管时是不被允许的。 |
| 11 | `InvalidParties` | 发送方和接收方是同一个地址。 |
| 12 | `BatchTooLarge` | `create_escrows_batch` 的列表超过了 `MAX_BATCH_SIZE`（100）。 |

诸如 `InvalidState`、`DeliveryNotFound`、`InsufficientFunds`、`DuplicateDelivery`、
`TimelockNotElapsed`、`Unauthorized`、`NotInitialized` 和 `ProtocolPaused` 等共享的失败
情形使用 `FaniLabError`。

## `DeliveryError` —— `delivery_contract`

| 代码 | 变体 | 含义 |
|------|---------|---------|
| 2 | `InvalidMetadata` | 配送元数据未通过验证（例如地点或重量限制）。 |
| 3 | `BatchTooLarge` | `create_deliveries_batch` 的列表超过了 `MAX_BATCH_SIZE`（100）。 |
| 4 | `InvalidDriver` | 司机地址与该次配送的发送方或接收方地址相同。 |
| 5 | `InvalidParties` | 发送方和接收方是同一个地址。 |
| 6 | `EscrowNotLocked` | 在需要已锁定托管资金的操作中，托管不存在或未处于锁定状态。 |

诸如 `InvalidState`、`Unauthorized`、`DeliveryNotFound` 和 `NotInitialized` 等共享的失败
情形使用 `FaniLabError`。

## `FleetError` —— `fleet_management_contract`

| 代码 | 变体 | 含义 |
|------|---------|---------|
| 4 | `FleetNotFound` | 给定的车队 ID 不存在对应的车队。 |
| 5 | `DriverAlreadyInvited` | 该司机已有一份针对此车队的待处理邀请。 |
| 6 | `InviteNotFound` | 该司机/车队组合不存在待处理的邀请。 |
| 7 | `DriverAlreadyActive` | 该司机已经是此车队的活跃成员。 |
| 8 | `NoPendingTreasuryChange` | 调用 `confirm_fleet_treasury_update` 时没有待处理的提
案。 |
| 10 | `FleetInactive` | 所请求的操作无效，因为该车队已被停用。 |
| 11 | `InvalidConfiguration` | 签名方配置包含无效的阈值，或车队在已处于激活状态时被重复激
活。 |
| 12 | `InternalStorageError` | 名册压缩操作读取了一个本应存在却为空的存储槽位。 |
| 13 | `DriverNotRegistered` | `accept_fleet_invite` 被一个在配置的身份/信誉合约中没有
`DriverProfile` 的地址调用（Issue #451）。 |
| 14 | `RosterFull` | 该车队已达到 `MAX_ROSTER_SIZE` 规定的活跃司机上限。 |

诸如 `AlreadyInitialized`、`NotInitialized`、`Unauthorized` 和 `TimelockNotElapsed` 等共
享的失败情形使用 `FaniLabError`。

## `SettlementError` —— `settlement_contract`

| 代码 | 变体 | 含义 |
|------|---------|---------|
| 1 | `SwapNotImplemented` | 遗留错误；结算兑换现通过配置的兑换路由器处理。 |
| 2 | `SwapRouterNotConfigured` | 尚未配置兑换路由器。 |
| 3 | `InvalidSwapParameters` | 兑换金额、代币对或最小输出值无效。 |
| 4 | `SwapOutputBelowMinimum` | 路由器的输出低于所请求的最小值。 |
| 5 | `InsufficientSwapBalance` | 结算合约未持有所请求的输入金额。 |
| 6 | `SwapInputNotConsumed` | 路由器未消耗精确等于已批准的输入金额。 |
| 7 | `InvalidSwapDeadline` | 兑换截止时间已过期，或超出了 300 秒的窗口期。 |

## 没有本地错误枚举的合约

`dispute_resolution_contract` 和 `identity_reputation_contract` 仅抛出 `FaniLabError`——
查找它们返回的任何错误代码时，请对照上方的共享表格。

## 解读原始错误

给定 `Error(Contract, #N)`，先确定是哪个合约的调用抛出了它。对合约特定的错误，对照该合
约自己的表格进行解析；共享的 `FaniLabError` 错误在所有合约中使用相同的代码映射。
