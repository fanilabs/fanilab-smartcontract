# Escrow 合约设计

> 本文档为简体中文版；英文原版见 [English](../../contract-design/escrow-design.md)。

## 概述

`escrow_contract` 是 FaniLab 物流平台的资金主干。它负责管理配送 Escrow 中 Stellar 资产（XLM、USDC 等）的锁定、释放与退还。平台上的每一笔配送都由一条 Escrow 记录背书，该记录在配送到达终态之前一直托管着资金。

**状态**：已实现（第一阶段）

---

## Escrow 生命周期与状态机

每条 Escrow 都遵循一个明确定义的状态机，通过 `EscrowStatus` 实现：

```
Locked ──► Released
  │
  ├──► Refunded
  │
  ├──► Holdback ──► Released   (release_holdback_escrow: recipient/admin)
  │        │
  │        ├──► Released       (release_expired_holdback: permissionless, after window)
  │        │
  │        ├──► Paused (via raise_dispute  ← fix #193)
  │        │
  │        └──► Paused (via freeze_funds from dispute_resolution_contract)
  │
  └──► Paused ──► Released
              ├──► Refunded
              └──► Split
```

> **Issue #193（已修复）：** `raise_dispute` 现在接受 `Locked` 和
> `Holdback` 两者作为起始状态。在该修复之前只接受 `Locked`，
> 这使得整个送达后的争议窗口完全不可达：在
> `confirm_delivery` 之后 Escrow 处于 `Holdback`，因此每一次提起
> 争议都会产生 `InvalidState`。经由 `raise_dispute` 的 `Holdback → Paused`
> 迁移现在已被允许，与既有的经由 `freeze_funds`（由
> `dispute_resolution_contract` 调用）的路径并存。

| 状态       | 含义                                                          |
|-------------|------------------------------------------------------------------|
| `Locked`    | 资金由合约托管。配送处于 pending/active/in-transit 状态。 |
| `Holdback`  | 收件人已确认送达。资金被托管，等待释放给司机。 |
| `Released`  | 资金已支付给司机（或车队金库）。终态。   |
| `Refunded`  | 资金已退还给寄件人。终态。                      |
| `Paused`    | 因存在进行中的争议，资金被冻结。                             |
| `Split`     | 资金经争议解决被拆分给寄件人和司机。终态。 |

`Holdback` 只能通过 `mark_holdback_escrow` 进入，该函数仅允许收件人
调用，并且由 `delivery_contract::confirm_delivery` 在确认送达时触发。
到达该状态意味着司机已经履行了配送义务并因此获得声誉加成，
资金已为其预留。

#### Holdback 过期（Issue #192）

`mark_holdback_escrow` 会在 `EscrowRecord` 上记录 `holdback_started_at`。
如果收件人始终不调用 `release_holdback_escrow`，也没有争议把该
Escrow 冻结为 `Paused`，那么司机的资金将无限期滞留在
`Holdback` 中，且没有任何无需许可的出口。一旦自
`holdback_started_at` 起经过的时长超过
`get_holdback_window()` 秒，**任何人**都可以调用
`release_expired_holdback(delivery_id)` 把该 Escrow 结算给司机
（扣除平台费用），并复用与 `release_holdback_escrow` 相同的结算
逻辑。在窗口期满之前调用会以 `EscrowError::TimelockNotElapsed`
回滚；对非 `Holdback` 状态的 Escrow（包括已被冻结为 `Paused` 的
Escrow）调用会以 `EscrowError::InvalidState` 回滚 —— 被冻结的
Escrow 不受 holdback 窗口影响，仍处于管理员仲裁路径上。

该窗口默认为 `DEFAULT_HOLDBACK_WINDOW_SECONDS`（3 天），并可由
管理员通过 `set_holdback_window` 配置，但受文档化的最小值
`MIN_HOLDBACK_WINDOW_SECONDS`（1 天）约束 —— 与
`dispute_resolution_contract` 中 `dispute_time_limit` 的先例保持
一致。

### 退款授权不变式

哪些状态允许退款、以及谁可以触发退款，是刻意设计成非对称的：

| Escrow 状态 | 寄件人可退款 | 管理员可退款 |
|--------------|-------------------|------------------|
| `Locked`     | 是 —— 确认送达前的取消 | 是 |
| `Holdback`   | **否** | 是（仲裁） |
| `Paused`     | **否** | 是（争议解决） |
| `Released` / `Refunded` / `Split` | 否 —— 终态 | 否 —— 终态 |

寄件人的单方面退款权限仅限于 `Locked` 状态。一旦 Escrow 越过该
状态 —— 无论是收件人确认了送达（`Holdback`），还是争议被提起
（`Paused`） —— 将资金退还给寄件人都属于仲裁结果，而非寄件人的
特权，`refund_escrow` 因此要求管理员介入。这保证了一笔已确认配送
的付款受到保护：从 `Holdback` 出发，Escrow 只能通过
`release_holdback_escrow` 结算给司机、通过 `freeze_funds` 为争议
而冻结，或由管理员解决。

### Escrow 记录结构

```rust
pub struct EscrowRecord {
    pub sender: Address,
    pub recipient: Address,
    pub driver: Address,
    pub token: Address,         // The Stellar asset contract address
    pub amount: i128,
    pub status: EscrowState,
    pub created_at: u64,
    pub expires_at: Option<u64>,
    pub disputed_by: Option<Address>,
    pub disputed_at: Option<u64>,
  pub fleet_id: Option<u64>,
}
```

---

## 关键函数

### `init(env, admin, token, platform_fee_bps)`
用以下参数初始化 Escrow 合约：
- 管理员地址（协议治理）
- 受支持的代币合约地址
- 以基点（basis points）表示的平台费率（例如 50 = 0.5%）

若被调用超过一次，则以 `AlreadyInitialized` 回滚。

### `set_dispute_resolution_contract(env, admin, dispute_contract)`
仅限管理员的函数，用于配置争议解决合约的地址，
该地址用于授权 `freeze_funds`。

### `create_escrow(env, sender, recipient, driver, delivery_id, token, amount, fleet_id)`
寄件人为一笔特定配送将资金锁定到 Escrow 中。该函数：
1. 将 `amount` 数量的已配置代币从寄件人转入合约
2. 创建一条状态为 `Locked` 的 `EscrowRecord`
3. 将 `created_at` 设为当前账本时间戳，并将 `expires_at` 设为默认过期时间
4. 存储可选的 `fleet_id`
5. 发出 `escrow_funded` 事件

调用必须由寄件人授权。所提供的代币必须与协议配置的代币一致，
且金额必须为正。

### `release_escrow(env, caller, delivery_id)`
释放一笔 `Locked` 状态的 Escrow。调用必须由收件人或管理员授权。

在支付之前，该函数会：
1. 检查是否配置了 `fleet_management_contract`，并查询该车队的付款地址（将资金重定向到车队金库，而非司机个人）
2. 检查是否配置了 `settlement_contract`，并查询司机偏好的资产以便进行跨币种兑换
3. 扣除平台费用并将其转给管理员
4. 将净额转账给付款地址

发出 `escrow_released` 事件。

### `refund_escrow(env, caller, delivery_id)`
将 Escrow 托管的资金退还给原寄件人。仅从 `Locked`、
`Holdback` 或 `Paused` 状态有效；其他任何状态都会以
`InvalidState` 拒绝。

授权调用方取决于状态，遵循上文的退款授权不变式：
- 从 `Locked` 出发：**寄件人**（即 `delivery_contract::cancel_delivery` 所使用的路径）或**管理员**
- 从 `Holdback` 或 `Paused` 出发：仅**管理员**

将全部金额转回寄件人，并将状态置为 `Refunded`。
发出 `escrow_refunded` 事件。

### `reclaim_expired_escrow(env, delivery_id)`
允许任何人在 Escrow 越过其 `expires_at` 时间戳后将其赎回。资金退
还给寄件人。仅从 `Locked` 状态有效；不受 `Holdback`/holdback 过期影
响。这可防止资金被无限期锁定。

### `release_expired_holdback(env, delivery_id)`
`release_holdback_escrow` 的无许可对应函数（Issue #192）。仅从
`Holdback` 状态有效，且仅当自 `holdback_started_at` 起经过的时长
超过 `get_holdback_window()` 秒。将 Escrow 结算给司机并扣除平台费
用，使用与 `release_holdback_escrow` 相同的结算逻辑。过早调用会以
`EscrowError::TimelockNotElapsed` 回滚；若 Escrow 不处于
`Holdback`（例如已被冻结为 `Paused`）则以 `EscrowError::InvalidState`
回滚。可防止消极的收件人无限期滞留司机的资金。

### `set_holdback_window(env, admin, new_window_seconds)` / `get_holdback_window(env)`
供 `release_expired_holdback` 使用的、可由管理员配置的 holdback
窗口。默认为 `DEFAULT_HOLDBACK_WINDOW_SECONDS`（3 天），且不能被设
置到低于 `MIN_HOLDBACK_WINDOW_SECONDS`（1 天）。

### `freeze_funds(env, caller, delivery_id)`
专供**争议解决合约**调用，用于在争议被提起时暂停一笔 Escrow。
将状态从 `Locked` 或 `Holdback` 迁移为 `Paused`。如果 Escrow 已处于
`Paused`，该调用是一次安全的空操作（no-op）。发出 `funds_frozen`
事件。

### `update_platform_fee(env, admin, new_fee_bps)`
仅限管理员的函数，用于更新平台费率。新费率不得超过
`MAX_PLATFORM_FEE_BPS`（1000 bps = 10%）。

### `get_escrow(env, delivery_id)`
只读视图函数，返回给定配送 ID 的完整 `EscrowRecord`。对链下索引
器以及配送合约的组合状态校验都很有用。

### 批处理与查询函数

- `get_escrows_by_sender(env, sender)` —— 返回某个寄件人的全部配送 ID
- `get_escrows_by_recipient(env, recipient)` —— 返回某个收件人的全部配送 ID
- `get_escrows_by_driver(env, driver)` —— 返回某个司机的全部配送 ID

---

## 费用模型

每次释放 Escrow 时都会扣除一笔平台费用：

```rust
platform_fee = amount * platform_fee_bps / 10_000
```

- 该费用被转账给管理员地址
- 其余部分支付给司机（或车队金库）
- 费用在初始化时设定，可由管理员更新

### 交易量分层

`set_volume_tiers(env, admin, tiers)` 允许管理员配置基于交易量的
费用折扣。`get_effective_fee_bps` 从后向前遍历存储的分层列表，
并在寄件人的交易量满足某个条目的 `volume_threshold` 时立即返回
该条目，因此该列表必须按 `volume_threshold` 严格升序排列，分层
选择才能正确。为了保证这一点，`set_volume_tiers` 会先校验分层
列表再写入存储，并在以下情况拒绝写入（返回
`EscrowError::InvalidFee`）：

- 列表未按 `volume_threshold` 严格升序排列（这同时也会拒绝
  重复的阈值），或
- 任一分层的 `discount_bps` 超过 `MAX_PLATFORM_FEE_BPS`
  （1000 bps = 10%）

空的分层向量是一种有效的、显式关闭分层机制的方式 —— 所有
寄件人都回退到基础的 `platform_fee_bps`。

---

## 跨合约交互

### 车队管理集成
当配置了车队管理合约时，Escrow 合约会查询
`get_payout_address(driver, fleet_id)`，将司机付款重定向到车队所有者
的金库钱包。

### 结算合约集成
当配置了结算合约时，Escrow 合约会在支付前查询
`get_driver_preference(driver)`。如果司机偏好另一种资产，结算合约
会在最终转账之前通过 Soroban AMM 执行一次货币兑换。

### 争议解决集成
配置的争议解决合约被授权调用 `freeze_funds`。
争议结果由 Escrow 管理员通过 `resolve_dispute` 或
`resolve_dispute_split` 解决；合约没有 `unfreeze_funds` 入口。

---

## 事件

| 主题                  | 发出方               | 载荷                              |
|------------------------|--------------------------|--------------------------------------|
| `escrow_funded`        | `create_escrow`          | `EscrowFundedEvent { delivery_id, sender, token, amount }` |
| `escrow_released`      | `release_escrow`         | `EscrowReleasedEvent { delivery_id, driver, amount, platform_fee }` |
| `escrow_refunded`      | `refund_escrow`          | `EscrowRefundedEvent { delivery_id, sender, amount }` |
| `funds_frozen`         | `freeze_funds`           | `(caller, timestamp)`                |
| `platform_fee_updated` | `update_platform_fee`    | `(new_fee_bps)`                      |
| `holdback_expired_released` | `release_expired_holdback` | `(driver, amount, platform_fee)` |
| `holdback_window_updated`   | `set_holdback_window`      | `(admin, new_window_seconds)`    |

---

## 安全考量

1. **访问控制**：只有授权合约（delivery、dispute）才能释放或退还 Escrow。管理员函数要求显式的管理员鉴权。
2. **重入保护**：所有状态变更都发生在外部代币转账之前。
3. **过期机制**：过期的 `Locked` Escrow 可由任何人通过 `reclaim_expired_escrow` 赎回，过期的 `Holdback` Escrow 可由任何人通过 `release_expired_holdback` 释放给司机，从而防止资金在任一状态下被永久锁定。
4. **暂停机制**：协议可由管理员暂停，在紧急维护期间停止一切资金流动。

---

## 相关文档

- [智能合约架构](../../architecture/smart-contract-architecture.md)
- [配送协议](../../protocol/delivery-protocol.md)
- [事件系统](../../architecture/event-system.md)
