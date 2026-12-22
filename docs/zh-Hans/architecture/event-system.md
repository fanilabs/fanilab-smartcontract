# FaniLab 集中式事件系统

> 本文档为简体中文版；英文原版见 [English](../../architecture/event-system.md)。

## 概述

FaniLab 各合约大多通过集中式的 `shared_types::events` 辅助工具在链上发出事件，但现存代码库中也存在若干内联（inline）主题字符串，它们对应的是在整合完成之前加入的事件，或至今仍属特例的主题。因此，权威的事实来源是实际代码本身，而不是"每个主题都必须经过同一个辅助模块路由"这一假设。

大多数事件发出遵循如下模式：
1. 来自 `shared_types::events` 的**主题辅助函数（topic helper）** —— 例如 `events::delivery_created(&env)`
2. 来自 `shared_types` 的**带类型的载荷结构体（typed payload struct）** —— 例如 `DeliveryCreatedEvent { ... }`

部分现存事件仍通过内联的 `Symbol::new(env, "...")` 调用发出，尤其是在管理员（admin）、争议（dispute）、扣留（holdback）和金库（treasury）相关流程中。本文档显式收录了这些主题，以便监控与索引文档与合约的当前行为保持一致。

---

## 模块布局

```
contracts/shared_types/lib.rs
├── pub mod events          ← all topic Symbol helpers
├── DeliveryCreatedEvent
├── EscrowFundedEvent
├── DriverAssignedEvent
├── DeliveryConfirmedEvent
├── EscrowReleasedEvent
├── DeliveryDisputedEvent
├── EscrowRefundedEvent
├── DisputeResolvedEvent
├── FleetRegisteredEvent
├── FleetTreasuryUpdatedEvent
├── DriverInvitedEvent
├── InviteAcceptedEvent
├── DriverRemovedEvent
├── DisputeRaisedEvent
├── DisputeResolvedRefundEvent
├── DisputeResolvedSplitEvent
├── DisputeResolvedPayoutEvent
├── DriverRegisteredEvent
├── UserRegisteredEvent
├── KycStatusUpdatedEvent
├── ReputationIncreasedEvent
└── ReputationDecreasedEvent
```

---

## 主题辅助函数

所有主题辅助函数都位于 `shared_types::events` 中。每个辅助函数封装了 `Symbol::new(env, "<name>")`：

| 辅助函数 | Symbol 字符串 | 使用方 |
|---|---|---|
| `delivery_created` | `"delivery_created"` | `delivery_contract` |
| `delivery_cancelled` | `"delivery_cancelled"` | `delivery_contract` |
| `delivery_in_transit` | `"delivery_in_transit"` | `delivery_contract` |
| `driver_assigned` | `"driver_assigned"` | `delivery_contract` |
| `delivery_confirmed` | `"delivery_confirmed"` | `delivery_contract` |
| `delivery_disputed` | `"delivery_disputed"` | `delivery_contract`、`escrow_contract` |
| `escrow_funded` | `"escrow_funded"` | `escrow_contract` |
| `escrow_released` | `"escrow_released"` | `escrow_contract` |
| `escrow_refunded` | `"escrow_refunded"` | `escrow_contract` |
| `dispute_resolved` | `"dispute_resolved"` | `escrow_contract` |
| `fleet_registered` | `"fleet_registered"` | `fleet_management_contract` |
| `fleet_treasury_updated` | `"fleet_treasury_updated"` | `fleet_management_contract` |
| `driver_invited` | `"driver_invited"` | `fleet_management_contract` |
| `invite_accepted` | `"invite_accepted"` | `fleet_management_contract` |
| `driver_removed` | `"driver_removed"` | `fleet_management_contract` |
| `dispute_raised` | `"dispute_raised"` | `dispute_resolution_contract` |
| `evidence_added` | `"evidence_added"` | `dispute_resolution_contract` |
| `dispute_resolved_refund` | `"dispute_resolved_refund"` | `dispute_resolution_contract` |
| `dispute_resolved_split` | `"dispute_resolved_split"` | `dispute_resolution_contract` |
| `dispute_resolved_payout` | `"dispute_resolved_payout"` | `dispute_resolution_contract` |
| `driver_registered` | `"driver_registered"` | `identity_reputation_contract` |
| `user_registered` | `"user_registered"` | `identity_reputation_contract` |
| `kyc_status_updated` | `"kyc_status_updated"` | `identity_reputation_contract` |
| `reputation_increased` | `"reputation_increased"` | `identity_reputation_contract` |
| `reputation_decreased` | `"reputation_decreased"` | `identity_reputation_contract` |
| `protocol_initialized` | `"protocol_initialized"` | `escrow_contract` |
| `fee_updated` | `"fee_updated"` | `escrow_contract` |
| `settlement_contract_proposed` | `"settlement_contract_proposed"` | `escrow_contract` |
| `settlement_contract_updated` | `"settlement_contract_updated"` | `escrow_contract` |
| `admin_transferred` | `"admin_transferred"` | `escrow_contract` |
| `protocol_pause_status_changed` | `"protocol_pause_status_changed"` | `escrow_contract` |
| `delivery_contract_initialized` | `"delivery_contract_initialized"` | `delivery_contract` |

除共享辅助函数集合之外，现存合约目前仍会发出一组内联主题，包括管理员名册事件、扣留/冻结事件、金库与签名者配置事件，以及清扫/交易量更新事件。

### 现存合约中仍存在的内联主题发出

| 主题字符串 | 发出函数 | 载荷形态 |
|---|---|---|
| `admin_added` | `dispute_resolution_contract::add_admin` | `(caller, new_admin)` |
| `admin_removed` | `dispute_resolution_contract::remove_admin` | `(caller, old_admin)` |
| `escrow_holdback_marked` | `escrow_contract::mark_holdback_escrow` | `(caller, timestamp)`，且主题元组中含 `delivery_id` |
| `funds_frozen` | `escrow_contract::freeze_funds` | `(caller, timestamp)`，且主题元组中含 `delivery_id` |
| `holdback_expired_released` | `escrow_contract::release_expired_holdback` | `(driver, amount, platform_fee)`，且主题元组中含 `delivery_id` |
| `holdback_window_updated` | `escrow_contract::set_holdback_window` | `(admin, new_window_seconds)` |
| `signers_configured` | `fleet_management_contract::configure_signers` | `(fleet_id, owner, threshold)` |
| `untracked_balance_swept` | `escrow_contract::sweep_untracked_balance` | `(token, untracked_balance, recipient)` |
| `volume_tiers_updated` | `escrow_contract::set_volume_tiers` | `(admin, tiers.len())` |
| `dispute_force_resolved` | `dispute_resolution_contract::force_resolve_dispute` | `(delivery_id)` |
| `dispute_penalty_updated` | `dispute_resolution_contract::set_dispute_reputation_penalty` | `(caller, old_penalty, penalty)` |
| `dispute_time_limit_updated` | `dispute_resolution_contract::update_dispute_time_limit` | `(caller, old_limit, new_limit)` |
| `fleet_deactivated` | `fleet_management_contract::deactivate_fleet` | `FleetDeactivatedEvent { fleet_id, caller }` |
| `fleet_owner_reassigned` | `fleet_management_contract::admin_reassign_fleet_owner` | `FleetOwnerReassignedEvent { fleet_id, admin, old_owner, new_owner }` |
| `fleet_treasury_force_updated` | `fleet_management_contract::force_update_fleet_treasury` | `FleetTreasuryForceUpdatedEvent { fleet_id, admin, old_treasury, new_treasury }` |

---

## 载荷结构体

每个事件主题都有对应的 `#[contracttype]` 结构体。所有结构体都派生（derive）了 `Clone, Debug, Eq, PartialEq`，并可通过 Soroban SDK 进行 XDR 序列化。

### 配送事件

#### `DeliveryCreatedEvent`
在创建新的配送记录时发出。
```rust
pub struct DeliveryCreatedEvent {
    pub delivery_id: u64,   // assigned delivery identifier
    pub sender: Address,    // address that created the delivery
}
```

#### `DriverAssignedEvent`
在为某个配送分配司机时发出。
```rust
pub struct DriverAssignedEvent {
    pub delivery_id: u64,
    pub driver: Address,
}
```

#### `DeliveryConfirmedEvent`
在收件人确认送达时发出。
```rust
pub struct DeliveryConfirmedEvent {
    pub delivery_id: u64,
    pub recipient: Address,
    pub timestamp: u64,     // ledger timestamp of confirmation
}
```

#### `DeliveryDisputedEvent`
在某个配送被置于争议（dispute）状态时发出（由 delivery_contract 或 escrow_contract 触发）。
```rust
pub struct DeliveryDisputedEvent {
    pub delivery_id: u64,
    pub reporter: Address,  // sender or recipient that raised the dispute
    pub timestamp: u64,
}
```

> **注意：** `delivery_cancelled` 和 `delivery_in_transit` 分别使用普通的元组载荷 `(delivery_id, address)` 与 `(delivery_id, driver, timestamp)`，因为这些轻量级事件不需要单独的结构体。

---

### Escrow 事件

#### `EscrowFundedEvent`
在创建配送并锁定 Escrow 资金时发出。
```rust
pub struct EscrowFundedEvent {
    pub delivery_id: u64,
    pub sender: Address,
    pub token: Address,     // token contract used for escrow
    pub amount: i128,
}
```

#### `EscrowReleasedEvent`
在锁定的 Escrow 被释放给司机时发出。**`escrow_released` 主题的所有发出方都必须使用该结构体。**

| 发出函数 | 路径 |
|---|---|
| `release_escrow` | 从 `Locked` 状态进行的常规收件人/管理员释放 |
| `release_holdback_escrow` | 从 `Holdback` 状态进行的结算释放（常规配送路径） |

```rust
pub struct EscrowReleasedEvent {
    pub delivery_id: u64,
    pub driver: Address,
    pub amount: i128,       // net amount after platform fee
    pub platform_fee: i128,
}
```

主题元组：`(events::escrow_released(&env),)` —— 单元素，主题中不含 delivery_id。

#### `EscrowRefundedEvent`
在 Escrow 被退还给寄件人时发出。**`escrow_refunded` 主题的所有发出方都必须使用该结构体。**

| 发出函数 | 路径 |
|---|---|
| `refund_escrow` | 由寄件人或管理员显式退款 |
| `reclaim_expired_escrow` | TTL 过期之后的无许可（permissionless）赎回 |

```rust
pub struct EscrowRefundedEvent {
    pub delivery_id: u64,
    pub sender: Address,
    pub amount: i128,
}
```

主题元组：`(events::escrow_refunded(&env),)` —— 单元素，主题中不含 delivery_id。

#### `DisputeResolvedEvent`
由 `escrow_contract` 在管理员解决争议（全额支付或全额退款）时发出。
```rust
pub struct DisputeResolvedEvent {
    pub delivery_id: u64,
    pub resolver: Address,  // admin address
}
```

---

### 车队事件

#### `FleetRegisteredEvent`
```rust
pub struct FleetRegisteredEvent {
    pub fleet_id: u64,
    pub owner: Address,
    pub treasury: Address,
}
```

#### `FleetTreasuryUpdatedEvent`
```rust
pub struct FleetTreasuryUpdatedEvent {
    pub fleet_id: u64,
    pub owner: Address,
    pub treasury: Address,  // new treasury address
}
```

#### `DriverInvitedEvent`
```rust
pub struct DriverInvitedEvent {
    pub fleet_id: u64,
    pub driver: Address,
}
```

#### `InviteAcceptedEvent`
```rust
pub struct InviteAcceptedEvent {
    pub fleet_id: u64,
    pub driver: Address,
}
```

#### `DriverRemovedEvent`
```rust
pub struct DriverRemovedEvent {
    pub fleet_id: u64,
    pub driver: Address,
}
```

---

### 争议解决事件

#### `DisputeRaisedEvent`
由 `dispute_resolution_contract` 在开启争议案件时发出。
```rust
pub struct DisputeRaisedEvent {
    pub delivery_id: u64,
    pub caller: Address,
}
```

> **注意：** `evidence_added` 使用元组载荷 `(caller, delivery_id, evidence_hash)`，因为 `BytesN<32>` 是 Soroban SDK 类型，不便嵌入 `shared_types` 结构体（该库使用 `#![no_std]`，且在载荷定义中应避免与 SDK 类型深度耦合）。该主题仍使用共享辅助函数 `events::evidence_added(&env)`。

#### `DisputeResolvedRefundEvent`
在争议以寄件人胜诉（退款）方式解决时发出。
```rust
pub struct DisputeResolvedRefundEvent {
    pub delivery_id: u64,
    pub caller: Address,    // admin resolver
    pub driver: Address,    // driver penalized
    pub penalty: u32,       // reputation points deducted
}
```

#### `DisputeResolvedSplitEvent`
在争议以拆分支付（split payout）方式解决时发出。
```rust
pub struct DisputeResolvedSplitEvent {
    pub delivery_id: u64,
    pub caller: Address,
}
```

#### `DisputeResolvedPayoutEvent`
在争议以司机胜诉（全额支付）方式解决时发出。
```rust
pub struct DisputeResolvedPayoutEvent {
    pub delivery_id: u64,
    pub caller: Address,
}
```

---

### 身份与声誉事件

#### `DriverRegisteredEvent`
```rust
pub struct DriverRegisteredEvent {
    pub driver: Address,
}
```

#### `UserRegisteredEvent`
```rust
pub struct UserRegisteredEvent {
    pub user: Address,
}
```

#### `KycStatusUpdatedEvent`
```rust
pub struct KycStatusUpdatedEvent {
    pub driver: Address,
    pub kyc_verified: bool,
}
```

#### `ReputationIncreasedEvent`
```rust
pub struct ReputationIncreasedEvent {
    pub driver: Address,
    pub delivery_id: u64,
    pub points: u32,
}
```

#### `ReputationDecreasedEvent`
```rust
pub struct ReputationDecreasedEvent {
    pub driver: Address,
    pub points: u32,
}
```

---

## 使用模式

每个需要发出事件的合约都必须：

1. 导入 `shared_types::events` 以及相关的载荷结构体：
   ```rust
   use shared_types::{events, DeliveryCreatedEvent};
   ```

2. 使用主题辅助函数和带类型的载荷发布事件：
   ```rust
   env.events().publish(
       (events::delivery_created(&env),),
       DeliveryCreatedEvent {
           delivery_id: delivery_id.value(),
           sender,
       },
   );
   ```

**不要**在事件主题中使用内联的 `Symbol::new(env, "delivery_created")`。该调用只应出现在 `shared_types::events` 内部。

### 主题元数规则

每个具名事件主题的主题元组（topic tuple）**必须是单元素元组** —— `(events::topic_name(&env),)`。**不要**把 `delivery_id` 或任何其他值作为第二个主题元素加入以实现按配送过滤；那会改变主题元数（arity），并破坏将载荷解码为带类型结构体的消费方。

如果未来需要按配送进行主题过滤，该主题的所有发出方必须一并修改，以保证形态统一，并且必须更新本文档以反映新的规范布局。

### 形态一致性规则

当多个函数发出同一主题时，它们**必须全部使用同一个带类型的载荷结构体**。对于在 `shared_types` 中已有对应 `#[contracttype]` 结构体的主题，不允许使用裸元组（bare tuple）。该规则适用于所有代码路径 —— 既包括罕见路径的发出方，也包括"常规路径"的发出方。

---

## 新增事件

1. 在 `shared_types::events` 中添加主题辅助函数：
   ```rust
   pub fn my_new_event(env: &Env) -> Symbol {
       Symbol::new(env, "my_new_event")
   }
   ```

2. 在 `shared_types` 中添加载荷结构体：
   ```rust
   #[contracttype]
   #[derive(Clone, Debug, Eq, PartialEq)]
   pub struct MyNewEvent {
       pub field: u64,
   }
   ```

3. 在合约中使用它们：
   ```rust
   use shared_types::{events, MyNewEvent};
   // ...
   env.events().publish(
       (events::my_new_event(&env),),
       MyNewEvent { field: value },
   );
   ```

4. 更新本文档。

---

## 链下索引

链下消费方（后端、分析系统）应订阅这些主题 Symbol。由于所有主题字符串都集中在此处，重命名一个事件只需在 `shared_types::events` 中修改一处 —— 外加本文档 —— 而无需在所有合约中执行 grep。

事件会被写入 Stellar 账本，可通过 Soroban RPC 的 `getEvents` 端点检索，并按 `contractId` 和 `topic` 过滤。
