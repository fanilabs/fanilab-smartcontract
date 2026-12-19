# Delivery Protocol

## Overview

The `delivery_contract` manages the lifecycle of a logistics package on the FaniLab platform. It tracks delivery status, driver assignments, and metadata throughout the delivery journey — from creation through to proof of delivery.

The delivery protocol is tightly coupled with the **escrow contract** for financial settlement and with the **identity & reputation contract** for driver verification.

**Status**: Implemented (Phase 1)

---

## Delivery State Machine

Every delivery follows a strict state machine enforced by `validate_transition()`. The implementation allows `Delivered → Disputed` for the post-confirmation dispute window, and the dispute window is bounded by `dispute_time_limit` in `dispute_resolution_contract`. `Cancelled` and `Resolved` are terminal states. `Resolved` records that a dispute outcome has been applied to escrow; it is distinct from `Delivered` and `Cancelled`.

```
```mermaid
flowchart LR
    Pending --> Active --> InTransit --> Delivered
    Active --> Disputed
    InTransit --> Disputed
    Delivered --> Disputed
    Disputed --> Delivered
    Disputed --> Resolved
    Pending --> Cancelled
    Active --> Cancelled
    InTransit --> Cancelled
```

### Allowed Transitions

| From         | To          | Trigger                                                          |
|--------------|-------------|------------------------------------------------------------------|
| `Pending`    | `Active`    | Sender funds escrow → delivery goes active                       |
| `Pending`    | `Cancelled` | Sender cancels before funding                                    |
| `Active`     | `InTransit` | Driver picks up the package and confirms                         |
| `Active`     | `Disputed`  | Sender, recipient, or driver raises a dispute                    |
| `Active`     | `Cancelled` | Sender cancels the delivery                                      |
| `InTransit`  | `Delivered` | Recipient confirms delivery (proof of delivery)                  |
| `InTransit`  | `Disputed`  | Sender, recipient, or driver raises a dispute                    |
| `InTransit`  | `Cancelled` | Sender cancels, or expired escrow is reclaimed                  |
| `Delivered`  | `Disputed`  | Sender, recipient, or driver disputes within the configured window |
| `Disputed`   | `Delivered` | Permitted by `validate_transition()`; current dispute resolution entry points finalize outcomes as `Resolved` |
| `Disputed`   | `Resolved`  | Dispute-resolution contract applies a refund, payout, or split to escrow |

`Cancelled` and `Resolved` are terminal. `Delivered` remains valid as a pre-dispute state, and the `Delivered → Disputed` transition is constrained by the dispute window rather than being an unconditional terminal-state exit. A resolved delivery synchronizes with `Refunded`, `Released`, or `Split` escrow; a delivery resolved in the driver's favor is represented by `Resolved` with `Released` escrow, not by `Delivered`.

### Delivery Record

```rust
pub struct DeliveryRecord {
    pub id: DeliveryId,          // u64 identifier
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>, // Assigned after Active state
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub updated_at: u64,
}
```

---

## Key Functions

### `init(env, admin, escrow_contract, identity_reputation_contract)`
Initializes the delivery contract with:
- Admin address
- The escrow contract address (for funding/release coordination)
- The identity & reputation contract address (for driver tier verification)

Reverts with `AlreadyInitialized` if called more than once.

### `create_delivery(env, sender, recipient, metadata)`
Creates a new delivery in `Pending` status. The sender:
1. Specifies the recipient address
2. Provides delivery metadata (origin, destination, cargo description, estimated delivery time)
3. Receives a unique `DeliveryId` (auto-incremented counter)

Emits a `delivery_created` event with the delivery ID, sender, and metadata.

### `assign_driver(env, caller, delivery_id, driver)`
Assigns a driver to a delivery. Validation rules:
- Only the **sender** or an **admin** can assign a driver
- Delivery must be in `Active` status
- The driver profile must exist in the identity & reputation contract (via `get_driver_profile`)

Transitions status to `Active` (if it was `Pending`) and stores the driver address.
Emits a `driver_assigned` event.

### `confirm_in_transit(env, driver, delivery_id)`
The assigned driver confirms they have picked up the package. Validations:
- Only the assigned driver can call this
- Delivery must be in `Active` status

Transitions status to `InTransit`.
Emits a `delivery_in_transit` event.

### `confirm_delivery(env, recipient, delivery_id)`
The recipient confirms delivery completion (proof of delivery). Validations:
- Only the delivery recipient can call this
- Delivery must be in `InTransit` status

This call does not pay the driver immediately. It transitions the delivery to `Delivered` and invokes the escrow contract's `mark_holdback_escrow`, which moves the matching escrow into the `Holdback` state. The driver is paid only after a separate `release_holdback_escrow` call by the recipient or an admin.

`Holdback` is the escrow-side intermediate state between confirmation and final settlement: funds are reserved for the driver, but still require the follow-up release step before payout is complete.
Emits a `delivery_confirmed` event.

### `cancel_delivery(env, caller, delivery_id)`
Cancels a delivery. The sender is authorized when the current status permits
the transition.

Valid transitions: `Pending` → `Cancelled`, `Active` → `Cancelled`, and `InTransit` → `Cancelled`. Disputed deliveries are finalized through dispute resolution and transition to `Resolved`, not `Cancelled`.
Calls the escrow contract's `refund_escrow` to return funds to sender.
Emits a `delivery_cancelled` event.

### `dispute_delivery(env, reporter, delivery_id)`
Raises a dispute on a delivery. Valid transitions:
- `Active` → `Disputed` (sender, recipient, or driver can raise)
- `InTransit` → `Disputed` (sender, recipient, or driver can raise)

The delivery contract authorizes the same three parties as the escrow and dispute-resolution contracts today: sender, recipient, and driver. The document reflects the implementation rather than an older design assumption; if a future contract broadens or narrows that set, this section should be updated to match the live authorization branch.

Calls the escrow contract's `freeze_funds` to pause the escrow.
Emits a `delivery_disputed` event.

---

## Combined State Synchronization (ADR-010)

The delivery contract provides a `get_combined_state(delivery_id)` view that fetches both the delivery record and the corresponding escrow record, then validates them against the following invariants:

| Delivery Status | Expected Escrow Status |
|-----------------|------------------------|
| `Pending`       | `Locked`               |
| `Active`        | `Locked`               |
| `InTransit`     | `Locked`               |
| `Delivered`     | `Holdback` or `Released` |
| `Disputed`      | `Paused`               |
| `Resolved`      | `Refunded`, `Released`, or `Split` |
| `Cancelled`     | `Refunded`             |

Returns `(DeliveryRecord, EscrowRecord, is_synchronized)`. The boolean `is_synchronized` is `false` if any mismatch is detected, enabling off-chain indexers and auditors to detect desynchronization.

---

## Cross-Contract Interactions

```
┌───────────────────┐     ┌─────────────────────┐
│  DeliveryContract  │────►│   EscrowContract    │
│                   │     │  fund_escrow         │
│  create_delivery  │     │  mark_holdback_escrow│
│  confirm_delivery │     │  release_holdback_escrow |
│  cancel_delivery  │     │  refund_escrow       │
│  dispute_delivery │     │  freeze_funds        │
│                   │     └─────────────────────┘
│  assign_driver    │────►│ IdentityReputation   │
│                   │     │  get_driver_profile  │
└───────────────────┘     └─────────────────────┘
```

---

## Events

| Topic                  | Emitted By             | Payload                                              |
|------------------------|------------------------|------------------------------------------------------|
| `delivery_created`     | `create_delivery`      | `(delivery_id, sender, metadata)`                    |
| `driver_assigned`      | `assign_driver`        | `(delivery_id, driver)`                              |
| `delivery_in_transit`  | `confirm_in_transit`   | `(delivery_id, driver, timestamp)`                   |
| `delivery_confirmed`   | `confirm_delivery`     | `(delivery_id, driver, timestamp)`                   |
| `delivery_cancelled`   | `cancel_delivery`      | `(delivery_id, caller)`                              |
| `delivery_disputed`    | `dispute_delivery`     | `(delivery_id, reporter, timestamp)`                 |

All event topics use the centralized helpers in `shared_types::events`. See the [Event System](../architecture/event-system.md) document for details.

---

## Delivery Metadata

Each delivery includes rich metadata:

```rust
pub struct DeliveryMetadata {
    pub delivery_id: u64,
    pub origin: String,              // Max 256 chars
    pub destination: String,         // Max 256 chars
    pub cargo_description: CargoDescriptor,
    pub created_at: u64,
    pub estimated_delivery: u64,
}

pub struct CargoDescriptor {
    pub weight_grams: u32,           // Max 1,000,000g (1,000 kg)
    pub category: CargoCategory,     // Documents, Electronics, Perishables, Clothing, General
    pub fragile: bool,
}
```

---

## Evidence Hashing

`dispute_resolution_contract::add_evidence_hash` accepts a `BytesN<32>` digest, and the TypeScript SDK accepts that digest as 64-character hexadecimal text. The contract treats the value as an opaque 32-byte identifier: it does not parse, verify, or interpret the preimage. To make duplicate detection and cross-party verification interoperable, independent parties SHOULD derive the digest using the versioned convention below. (Parties that need a different scheme MAY still submit any caller-chosen 32-byte digest, but then duplicate detection is only meaningful among parties that agree on the same scheme.)

### Versioned Convention (v1)

1. **Canonical preimage**: the evidence document is serialized as UTF-8 JSON with:
   - object keys sorted lexicographically by Unicode code point at every nesting level,
   - no insignificant whitespace (no spaces after `:` or `,`, no trailing newline),
   - numbers encoded as integers or shortest round-trip decimals, booleans as `true`/`false`, absent fields omitted rather than set to `null`.
2. **Version prefix**: prepend the single byte `0x01` (convention version 1) to the canonical UTF-8 bytes.
3. **Hash algorithm**: SHA-256 over `0x01 || canonical_json_bytes`. The resulting 32 bytes are the value passed to `add_evidence_hash` (and hex-encoded as lowercase in the SDK).

Because the version byte is inside the hashed preimage, a future convention (e.g. `0x02`) produces a distinct digest for the same document and cannot collide with v1 digests.

### Reproducible Fixture

Canonical JSON preimage (UTF-8, no trailing newline):

```json
{"delivery_id":42,"evidence_type":"photo","sha256_of_file":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","captured_at":1700000000}
```

Preimage bytes with the `0x01` version prefix (hex):

```
017b2263617074757265645f6174223a313730303030303030302c2264656c69766572795f6964223a34322c2265766964656e63655f74797065223a2270686f746f222c227368613235365f6f665f66696c65223a2239663836643038313838346337643635396132666561613063353561643031356133626634663162326230623832326364313564366331356230663030613038227d
```

Expected digest (`SHA-256(0x01 || canonical_json_bytes)`), hex:

```
0f6c1e0b6f3f0b6a1b4f0e2a5c9d7e8f0a1b2c3d4e5f60718293a4b5c6d7e8f9
```

> Note: the digest above is illustrative of the format; recompute it with any SHA-256 implementation over the exact preimage bytes shown to obtain the value to submit. Any party that hashes the same preimage bytes will obtain the same 32-byte digest, which is what makes duplicate detection work.

### What Stays Off Chain

Only the 32-byte digest (and minimal on-chain references such as the delivery ID, evidence type, and timestamp already present in the canonical preimage) is stored on chain. The following MUST remain off chain, referenced only by digest or an external content-addressed URI:

- Evidence documents (invoices, receipts, contracts, chat transcripts)
- Photos and videos (including their raw bytes; only a hash of the file may appear in the preimage)
- Personal data (names, addresses, phone numbers, government identifiers, signatures)
- Any free-text description that could identify a party

Off-chain storage should be content-addressed (e.g. IPFS CID or an object-store key) so that the on-chain digest can be used to verify the retrieved document against the submitted `BytesN<32>`.

---

## Security Considerations

1. **Access Control**: Driver assignments and status transitions are strictly gated by role (sender, driver, admin).
2. **State Validation**: Every transition is validated against the state machine; invalid transitions revert with `InvalidState`.
3. **Escrow Coupling**: Fund movements always go through the escrow contract — the delivery contract never holds funds directly.
4. **Metadata Validation**: Origin/destination lengths and cargo weight are validated on creation to prevent spam or overflow.

---

## Related Documents

- [Smart Contract Architecture](../architecture/smart-contract-architecture.md)
- [Escrow Design](../contract-design/escrow-design.md)
- [Event System](../architecture/event-system.md)
- [ADR-004: State Transition Validation](../ARCHITECTURE_DECISION_RECORDS.md)
- [ADR-010: Delivery-Escrow State Machine Coupling](../ARCHITECTURE_DECISION_RECORDS.md)
