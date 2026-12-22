# FaniLab Centralized Event System

## Overview

The FaniLab contracts mostly emit on-chain events through the centralized `shared_types::events` helpers, but the live codebase also contains a number of inline topic strings for events that were added before the consolidation or that remain special-case topics. The authoritative source of truth is therefore the actual code, not the assumption that every topic must be routed through one helper module.

Most event emits follow this pattern:
1. A **topic helper** from `shared_types::events` — e.g., `events::delivery_created(&env)`
2. A **typed payload struct** from `shared_types` — e.g., `DeliveryCreatedEvent { ... }`

Some live events are still emitted with inline `Symbol::new(env, "...")` calls, especially in admin, dispute, holdback, and treasury flows. Those topics are included here explicitly so the monitoring and indexing documentation matches the current contract behavior.

---

## Module Layout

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

## Topic Helpers

All topic helpers live in `shared_types::events`. Each helper wraps `Symbol::new(env, "<name>")`:

| Helper | Symbol string | Used by |
|---|---|---|
| `delivery_created` | `"delivery_created"` | `delivery_contract` |
| `delivery_cancelled` | `"delivery_cancelled"` | `delivery_contract` |
| `delivery_in_transit` | `"delivery_in_transit"` | `delivery_contract` |
| `driver_assigned` | `"driver_assigned"` | `delivery_contract` |
| `delivery_confirmed` | `"delivery_confirmed"` | `delivery_contract` |
| `delivery_disputed` | `"delivery_disputed"` | `delivery_contract`, `escrow_contract` |
| `escrow_funded` | `"escrow_funded"` | `escrow_contract` |
| `escrow_released` | `"escrow_released"` | `escrow_contract` |
| `escrow_refunded` | `"escrow_refunded"` | `escrow_contract` |
| `dispute_resolved` | `"dispute_resolved"` | `escrow_contract`, `delivery_contract` |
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
| `authorized_contract_updated` | `"authorized_contract_updated"` | `identity_reputation_contract` |
| `delivery_contract_updated` | `"delivery_contract_updated"` | `identity_reputation_contract` |
| `dispute_contract_updated` | `"dispute_contract_updated"` | `identity_reputation_contract` |
| `reputation_config_updated` | `"reputation_config_updated"` | `identity_reputation_contract` |
| `protocol_initialized` | `"protocol_initialized"` | `escrow_contract` |
| `fee_updated` | `"fee_updated"` | `escrow_contract` |
| `settlement_contract_proposed` | `"settlement_contract_proposed"` | `escrow_contract` |
| `settlement_contract_updated` | `"settlement_contract_updated"` | `escrow_contract` |
| `admin_transferred` | `"admin_transferred"` | `escrow_contract` |
| `admin_proposed` | `"admin_proposed"` | `escrow_contract` |
| `admin_proposal_cancelled` | `"admin_proposal_cancelled"` | `escrow_contract` |
| `protocol_pause_status_changed` | `"protocol_pause_status_changed"` | `escrow_contract` |
| `delivery_contract_initialized` | `"delivery_contract_initialized"` | `delivery_contract` |

The live contracts currently still emit a set of inline topics in addition to the shared helper set. These include admin roster events, holdback/freeze events, treasury and signer configuration events, and sweep/volume updates.

### Inline topic emissions still present in live contracts

| Topic string | Emitting function(s) | Payload shape |
|---|---|---|
| `admin_added` | `dispute_resolution_contract::add_admin` | `(caller, new_admin)` |
| `admin_removed` | `dispute_resolution_contract::remove_admin` | `(caller, old_admin)` |
| `escrow_holdback_marked` | `escrow_contract::mark_holdback_escrow` | `(caller, timestamp)` with `delivery_id` in the topic tuple |
| `funds_frozen` | `escrow_contract::freeze_funds` | `(caller, timestamp)` with `delivery_id` in the topic tuple |
| `holdback_expired_released` | `escrow_contract::release_expired_holdback` | `(driver, amount, platform_fee)` with `delivery_id` in the topic tuple |
| `holdback_window_updated` | `escrow_contract::set_holdback_window` | `(admin, new_window_seconds)` |
| `signers_configured` | `fleet_management_contract::configure_signers` | `(fleet_id, owner, threshold)` |
| `untracked_balance_swept` | `escrow_contract::sweep_untracked_balance` | `(token, untracked_balance, recipient)` |
| `volume_tiers_updated` | `escrow_contract::set_volume_tiers` | `(admin, tiers.len())` |
| `dispute_force_resolved` | `dispute_resolution_contract::force_resolve_dispute` | `(delivery_id)` |
| `dispute_penalty_updated` | `dispute_resolution_contract::set_dispute_reputation_penalty` | `(caller, old_penalty, penalty)` |
| `dispute_reward_updated` | `dispute_resolution_contract::set_dispute_reputation_reward` | `(caller, old_reward, reward)` |
| `dispute_split_penalty_updated` | `dispute_resolution_contract::set_dispute_split_penalty` | `(caller, old_penalty, penalty)` |
| `dispute_time_limit_updated` | `dispute_resolution_contract::update_dispute_time_limit` | `(caller, old_limit, new_limit)` |
| `fleet_deactivated` | `fleet_management_contract::deactivate_fleet` | `FleetDeactivatedEvent { fleet_id, caller }` |
| `fleet_owner_reassigned` | `fleet_management_contract::accept_fleet_owner_reassignment` | `FleetOwnerReassignedEvent { fleet_id, admin, old_owner, new_owner }` |
| `fleet_treasury_force_updated` | `fleet_management_contract::force_update_fleet_treasury` | `FleetTreasuryForceUpdatedEvent { fleet_id, admin, old_treasury, new_treasury }` |

---

## Payload Structs

Each event topic has a corresponding `#[contracttype]` struct. All structs derive `Clone, Debug, Eq, PartialEq` and are XDR-serializable via the Soroban SDK.

### Delivery Events

#### `DeliveryCreatedEvent`
Emitted when a new delivery record is created.
```rust
pub struct DeliveryCreatedEvent {
    pub delivery_id: u64,   // assigned delivery identifier
    pub sender: Address,    // address that created the delivery
}
```

#### `DriverAssignedEvent`
Emitted when a driver is assigned to a delivery.
```rust
pub struct DriverAssignedEvent {
    pub delivery_id: u64,
    pub driver: Address,
}
```

#### `DeliveryConfirmedEvent`
Emitted when the recipient confirms delivery.
```rust
pub struct DeliveryConfirmedEvent {
    pub delivery_id: u64,
    pub recipient: Address,
    pub timestamp: u64,     // ledger timestamp of confirmation
}
```

#### `DeliveryDisputedEvent`
Emitted when a delivery is placed in dispute (by delivery_contract or escrow_contract).
```rust
pub struct DeliveryDisputedEvent {
    pub delivery_id: u64,
    pub reporter: Address,  // sender or recipient that raised the dispute
    pub timestamp: u64,
}
```

> **Note:** `delivery_cancelled` and `delivery_in_transit` use plain tuple payloads, as no separate struct is required for these lightweight events. `delivery_cancelled`'s payload is `(delivery_id, sender, refund_amount)` — a three-element tuple since Issue #538 added `refund_amount` (0 when the delivery had no escrow attached) — not the two-element `(delivery_id, address)` shape this note previously described. `delivery_in_transit`'s payload is `(delivery_id, driver, timestamp)`.

---

### Escrow Events

#### `EscrowFundedEvent`
Emitted when escrow funds are locked on delivery creation.
```rust
pub struct EscrowFundedEvent {
    pub delivery_id: u64,
    pub sender: Address,
    pub token: Address,     // token contract used for escrow
    pub amount: i128,
}
```

#### `EscrowReleasedEvent`
Emitted when locked escrow is released to the driver. **All emitters of the `escrow_released` topic must use this struct.**

| Emitter function | Path |
|---|---|
| `release_escrow` | normal recipient/admin release from `Locked` state |
| `release_holdback_escrow` | settlement release from `Holdback` state (normal delivery path) |

```rust
pub struct EscrowReleasedEvent {
    pub delivery_id: u64,
    pub driver: Address,
    pub amount: i128,       // net amount after platform fee
    pub platform_fee: i128,
}
```

Topic tuple: `(events::escrow_released(&env),)` — single-element, no delivery_id in topics.

#### `EscrowRefundedEvent`
Emitted when escrow is refunded to the sender. **All emitters of the `escrow_refunded` topic must use this struct.**

| Emitter function | Path |
|---|---|
| `refund_escrow` | explicit refund by sender or admin |
| `reclaim_expired_escrow` | permissionless reclaim after TTL expiry |

```rust
pub struct EscrowRefundedEvent {
    pub delivery_id: u64,
    pub sender: Address,
    pub amount: i128,
}
```

Topic tuple: `(events::escrow_refunded(&env),)` — single-element, no delivery_id in topics.

#### `DisputeResolvedEvent`
Emitted by `escrow_contract` when an admin resolves a dispute (full payout or full refund), and by `delivery_contract`'s `resolve_dispute` when the configured `dispute_resolution_contract` transitions a delivery from `Disputed` to `Resolved`.
```rust
pub struct DisputeResolvedEvent {
    pub delivery_id: u64,
    pub resolver: Address,  // admin address
}
```

---

### Fleet Events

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

### Dispute Resolution Events

#### `DisputeRaisedEvent`
Emitted by `dispute_resolution_contract` when a dispute case is opened.
```rust
pub struct DisputeRaisedEvent {
    pub delivery_id: u64,
    pub caller: Address,
}
```

> **Note:** `evidence_added` uses a tuple payload `(caller, delivery_id, evidence_hash)` because `BytesN<32>` is a Soroban SDK type that is not practical to embed in a `shared_types` struct (which uses `#![no_std]` and should avoid deep SDK type coupling in payload definitions). The topic still uses the shared helper `events::evidence_added(&env)`.

#### `DisputeResolvedRefundEvent`
Emitted when dispute is resolved in favor of the sender (refund).
```rust
pub struct DisputeResolvedRefundEvent {
    pub delivery_id: u64,
    pub caller: Address,    // admin resolver
    pub driver: Address,    // driver penalized
    pub penalty: u32,       // reputation points deducted
}
```

#### `DisputeResolvedSplitEvent`
Emitted when dispute is resolved with a split payout.
```rust
pub struct DisputeResolvedSplitEvent {
    pub delivery_id: u64,
    pub caller: Address,
}
```

#### `DisputeResolvedPayoutEvent`
Emitted when dispute is resolved in favor of the driver (full payout).
```rust
pub struct DisputeResolvedPayoutEvent {
    pub delivery_id: u64,
    pub caller: Address,
}
```

---

### Identity & Reputation Events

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

## Usage Pattern

Every contract that emits events must:

1. Import `shared_types::events` and the relevant payload struct:
   ```rust
   use shared_types::{events, DeliveryCreatedEvent};
   ```

2. Publish with the topic helper and typed payload:
   ```rust
   env.events().publish(
       (events::delivery_created(&env),),
       DeliveryCreatedEvent {
           delivery_id: delivery_id.value(),
           sender,
       },
   );
   ```

Do **not** use inline `Symbol::new(env, "delivery_created")` in an event topic. That call belongs inside `shared_types::events` only.

### Topic arity rule

The topic tuple for every named event topic **must be a single-element tuple** — `(events::topic_name(&env),)`. Do **not** add `delivery_id` or any other value as a second topic element to create per-delivery filtering; that changes the topic arity and breaks consumers that decode the payload as the typed struct.

If per-delivery topic filtering is required in the future, all emitters of that topic must be changed together so the shape stays uniform, and this document must be updated to reflect the new canonical layout.

### Shape consistency rule

When multiple functions emit the same topic, they **must all use the same typed payload struct**. Bare tuples are not permitted for topics that have a corresponding `#[contracttype]` struct in `shared_types`. This rule applies across all code paths — including rare and "normal path" emitters alike.

---

## Adding New Events

1. Add a topic helper function to `shared_types::events`:
   ```rust
   pub fn my_new_event(env: &Env) -> Symbol {
       Symbol::new(env, "my_new_event")
   }
   ```

2. Add a payload struct in `shared_types`:
   ```rust
   #[contracttype]
   #[derive(Clone, Debug, Eq, PartialEq)]
   pub struct MyNewEvent {
       pub field: u64,
   }
   ```

3. Use them in the contract:
   ```rust
   use shared_types::{events, MyNewEvent};
   // ...
   env.events().publish(
       (events::my_new_event(&env),),
       MyNewEvent { field: value },
   );
   ```

4. Update this document.

---

## Off-chain Indexing

Off-chain consumers (backend, analytics) should subscribe to these topic symbols. Because all topic strings are centralized here, renaming an event requires only a single change in `shared_types::events` — and this document — not a grep across all contracts.

Events are emitted to the Stellar ledger and can be retrieved via the Soroban RPC `getEvents` endpoint, filtering by `contractId` and `topic`.
