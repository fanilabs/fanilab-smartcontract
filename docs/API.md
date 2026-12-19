# FaniLab Smart Contract API Reference

Complete API documentation for all FaniLab smart contracts.

## Table of Contents
- [Indexing & Enumeration](#indexing--enumeration)
- [Escrow Contract](#escrow-contract)
- [Delivery Contract](#delivery-contract)
- [Dispute Resolution Contract](#dispute-resolution-contract)
- [Fleet Management Contract](#fleet-management-contract)
- [Identity Reputation Contract](#identity-reputation-contract)
- [Settlement Contract](#settlement-contract)
- [Shared Types](#shared-types)

---

## Indexing & Enumeration

The protocol supports on-chain secondary indexes to enable efficient queries without requiring off-chain indexers.

### On-Chain Indexes

Secondary indexes are maintained alongside primary records in persistent storage for:
- **Deliveries by Sender** — all delivery IDs initiated by a given sender
- **Deliveries by Recipient** — all delivery IDs with a given recipient
- **Deliveries by Driver** — all delivery IDs assigned to a given driver
- **Escrows by Sender** — all escrow delivery IDs initiated by a given sender
- **Escrows by Recipient** — all escrow delivery IDs for a given recipient
- **Escrows by Driver** — all escrow delivery IDs assigned to a given driver
- **Fleet Rosters** — all drivers (pending and active) in a fleet

These indexes are automatically maintained by the respective contracts and are bounded to prevent unbounded storage growth (max 10,000 entries per index).

#### Query Functions

**Delivery Contract:**
- `get_deliveries_by_sender(sender: Address) -> Vec<DeliveryId>` — all deliveries by sender
- `get_deliveries_by_recipient(recipient: Address) -> Vec<DeliveryId>` — all deliveries to recipient
- `get_deliveries_by_driver(driver: Address) -> Vec<DeliveryId>` — all deliveries assigned to a driver
- `get_deliveries_page(owner: Address, kind: u32, offset: u32, limit: u32) -> Vec<DeliveryId>` — a page from a delivery index

**Escrow Contract:**
- `get_escrows_by_sender(sender: Address) -> Vec<u64>` — all escrow delivery IDs by sender
- `get_escrows_by_recipient(recipient: Address) -> Vec<u64>` — all escrow delivery IDs for recipient
- `get_escrows_by_driver(driver: Address) -> Vec<u64>` — all escrow delivery IDs for driver
- `get_escrows_page(owner: Address, kind: u32, offset: u32, limit: u32) -> Vec<u64>` — a page from an escrow index

**Fleet Management Contract:**
- `get_fleet_roster(fleet_id: FleetId, offset: u32, limit: u32) -> Vec<Address>` — a page of active drivers in a fleet (limit clamped to 100)
- `get_fleet_roster_generation(fleet_id: FleetId) -> u64` — the roster generation for a fleet; increments on every membership change

### Pagination Guidelines

Use `get_deliveries_page` and `get_escrows_page` to retrieve indexes larger
than one page. Both accept a zero-based `offset` and a `limit` that is clamped
to 100; request subsequent pages by increasing the offset by the number of
records returned (for example, offsets 0, 100, 200 with a limit of 100).
`kind` selects the index: `0` = sender, `1` = recipient, and `2` = driver.
An unknown owner or offset beyond the end returns an empty vector. The
non-paginated sender/recipient/driver getters are convenient for small indexes
but return at most the first 100 records; use the page methods to enumerate
larger indexes.

### Interim: Event-Replay Indexing

For off-chain applications requiring advanced queries (e.g., deliveries in a specific date range, by cargo category, or paginated results), the recommended interim approach is **event-replay indexing**:

1. **Collect Events** — Replay all contract events from genesis ledger or a known snapshot
2. **Build Local Index** — Maintain a searchable database (e.g., PostgreSQL, Elasticsearch) of parsed events
3. **Subscribe to New Events** — Listen for new events via Soroban RPC and keep the local index current
4. **Query Locally** — Answer complex queries against the local index

**Key Event Types for Indexing:**
- `delivery_created(delivery_id, sender)` — track creation timestamps, sender, cargo details
- `escrow_funded(delivery_id)` — track escrow amounts, tokens
- `driver_assigned(delivery_id, driver)` — track driver assignments
- `delivery_confirmed(delivery_id, recipient)` — track completion
- `delivery_disputed(delivery_id, reporter)` — track disputes
- `invite_accepted(fleet_id, driver)` — track fleet membership changes
- `driver_removed(fleet_id, driver)` — track driver removal

**Advantages:**
- Full historical data and audit trail
- Advanced queries without modifying contracts
- Efficient pagination and filtering
- Off-chain resilience (local index persists independently)

**Disadvantages:**
- Requires external infrastructure
- Potential sync lag between on-chain and off-chain state
- Higher operational complexity

---

## Escrow Contract

Manages financial security for deliveries through locked funds.

### Initialization

#### `init`
Initialize the escrow contract with admin and platform settings.

**Parameters:**
- `admin: Address` - Admin account with privileged operations
- `token: Address` - Configured Stellar token contract; must implement the token `decimals()` interface
- `platform_fee_bps: u32` - Platform fee in basis points (e.g., 250 = 2.5%)

**Authorization:** Contract deployer

**Example:**
```rust
escrow_contract.init(
    &admin_address,
    &token_address,
    250 // 2.5% fee
);
```

### Admin Operations

#### `update_platform_fee`
Update the platform fee percentage.

**Parameters:**
- `admin: Address` - Current admin address
- `new_fee_bps: u32` - New fee in basis points (max 1000 = 10%)

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not admin
- `InvalidFee` - Fee exceeds 10%

**Example:**
```rust
escrow_contract.update_platform_fee(
    &admin_address,
    500 // 5% fee
);
```

#### `propose_admin`
Initiate admin transfer to a new address. The current admin can cancel a
pending nomination with `cancel_admin_proposal` before the proposed admin
accepts. This emits `admin_proposed` with `(current_admin, new_admin)`.

**Parameters:**
- `current_admin: Address` - Current admin address
- `new_admin: Address` - Proposed new admin

**Authorization:** Current admin

**Example:**
```rust
escrow_contract.propose_admin(
    &current_admin,
    &new_admin_address
);
```

#### `cancel_admin_proposal`
Cancel the pending admin nomination. Only the current admin may cancel, and a
proposal must be pending. Emits `admin_proposal_cancelled` with
`(current_admin, cancelled_admin)`.

**Parameters:**
- `current_admin: Address` - Current admin address

**Authorization:** Current admin

**Errors:**
- `Unauthorized` - Caller is not the current admin
- `InvalidState` - No admin proposal is pending

**Example:**
```rust
escrow_contract.cancel_admin_proposal(&current_admin);
```

#### `accept_admin`
Complete admin transfer (called by proposed admin).

**Parameters:**
- `new_admin: Address` - New admin accepting the role

**Authorization:** Proposed admin

**Example:**
```rust
escrow_contract.accept_admin(&new_admin_address);
```

#### `set_settlement_contract`
Configure settlement contract for currency swaps.

**Parameters:**
- `admin: Address` - Admin address
- `settlement_contract: Address` - Settlement contract address

**Authorization:** Admin only

#### `confirm_settlement_contract`
Apply a previously proposed settlement-contract change once its timelock has
elapsed. `set_settlement_contract` only *proposes* the change; this function
makes it effective. If the `SETTLEMENT_CONTRACT_TIMELOCK_SECONDS` (3 days)
window has not yet passed, the call fails, so a compromised admin key cannot
silently repoint payouts without the delay window. See
[`set_settlement_contract`](#set_settlement_contract),
[`get_pending_settlement_contract`](#get_pending_settlement_contract), and
[`clear_settlement_contract`](#clear_settlement_contract) for the full timelock
trio.

**Parameters:**
- `admin: Address` - Admin address

**Authorization:** Admin only

**Errors:**
- `NoPendingSettlementChange` - No settlement-contract proposal is awaiting confirmation
- `TimelockNotElapsed` - The 3-day timelock has not yet elapsed

**Events:** `settlement_contract_updated`

**Example:**
```rust
escrow_contract.confirm_settlement_contract(&admin_address);
```

#### `clear_settlement_contract`
Unset a previously configured settlement contract. After clearing,
`get_settlement_contract` returns `None` and payouts stop routing through
settlement swaps. Also removes any pending (timelocked) settlement-contract
change. Clearing when nothing is configured is a no-op that still succeeds.

**Parameters:**
- `admin: Address` - Admin address

**Authorization:** Admin only

**Example:**
```rust
escrow_contract.clear_settlement_contract(&admin_address);
```

#### `set_fleet_management_contract`
Configure the fleet-management contract consulted during driver payouts. When
set, `payout_driver` calls `get_payout_address(driver, fleet_id)` on it for any
escrow that carries a `fleet_id` and sends the driver's earnings to the address
it returns.

**Parameters:**
- `admin: Address` - Admin address
- `fleet_contract: Address` - Fleet-management contract address

**Authorization:** Admin only

**Example:**
```rust
escrow_contract.set_fleet_management_contract(
    &admin_address,
    &fleet_contract_address
);
```

#### `clear_fleet_management_contract`
Unset a previously configured fleet-management contract (Issue #239), mirroring
`clear_settlement_contract`. After clearing, `get_fleet_management_contract`
returns `None` and payouts for fleet-linked escrows fall back to paying the
driver directly instead of routing through a cross-contract
`get_payout_address` call. Clearing when nothing is configured is a no-op that
still succeeds.

**Parameters:**
- `admin: Address` - Admin address

**Authorization:** Admin only

**Note — no `clear_dispute_resolution_contract`:** `set_dispute_resolution_contract`
deliberately has no clearing counterpart. `freeze_funds` pins its caller to the
configured dispute-resolution contract and reads that address expecting it to be
present, so unsetting it would permanently disable the protocol's ability to
freeze a suspicious escrow. The intended remedy for a misbehaving dispute
contract is to repoint it with `set_dispute_resolution_contract`, not to remove
the integration.

#### `set_dispute_resolution_contract`
Configure the dispute-resolution contract consulted by `freeze_funds`. When set,
`freeze_funds` delegates the dispute to it via `get_driver_preference`; the
address is expected to remain present (see the note above — there is no unsetting
counterpart).

**Parameters:**
- `admin: Address` - Admin address
- `dispute_contract: Address` - Dispute-resolution contract address

**Authorization:** Admin only

**Example:**
```rust
escrow_contract.set_dispute_resolution_contract(
    &admin_address,
    &dispute_contract_address
);
```

#### `set_delivery_contract`
Configure the delivery contract address that `create_escrow` and
`create_escrows_batch` cross-call to verify delivery integrity (Issue #295).
This call proposes a new address; the active address remains unchanged until
the three-day review period elapses and `confirm_delivery_contract` is called.

When configured, both creation entry points:
1. Confirm that a delivery record for the supplied `delivery_id` exists
   (panics with `DeliveryNotFound` if not, reverting the escrow creation and
   preventing orphaned or permanently-consumed delivery IDs).
2. Verify the supplied `recipient` matches the delivery record.
3. Verify the supplied `driver` matches the delivery record's driver **if** a
   driver has already been assigned (`assign_driver` has been called). If the
   driver field is still `None` the check is deferred — escrow creation may
   precede driver assignment.

When **not** configured (i.e. `get_delivery_contract` returns `None`), both
functions behave exactly as before this change, making the check fully opt-in
for existing deployments.

**Design note:** the check adds one `get_delivery` cross-contract call to the
escrow-creation hot path. The integrity benefit — preventing orphaned escrows and
mismatched-party escrows that permanently consume a `delivery_id` via the
`DuplicateDelivery` guard — is judged to outweigh the resource cost for
deployments that enable it. Deployments that cannot afford the overhead may
leave the delivery contract unconfigured.

**Parameters:**
- `admin: Address` - Admin address (must match the stored admin)
- `delivery_contract: Address` - Address of the deployed `delivery_contract`

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not the configured admin
- `NotInitialized` - Contract has not been initialised

**Events:** `delivery_contract_change_proposed`; confirmation emits
`delivery_contract_updated`.

#### `confirm_delivery_contract`
Apply the pending delivery contract after its three-day review period.

**Parameters:** none

**Authorization:** Permissionless after the proposal's activation time

**Example:**
```rust
escrow_contract.set_delivery_contract(
    &admin_address,
    &delivery_contract_address,
);
```

#### `get_delivery_contract`
Return the configured delivery contract address, or `None` if delivery
verification is disabled.

**Parameters:** none

**Returns:** `Option<Address>`

**Example:**
```rust
let addr: Option<Address> = escrow_contract.get_delivery_contract();
```

#### `update_slippage_tolerance`
Update the slippage tolerance (in basis points) used when settlement swaps are
executed. The default is 500 (5%); the maximum is 10000 (100%).

**Parameters:**
- `admin: Address` - Admin address
- `new_slippage_bps: u32` - New slippage tolerance in basis points (max 10000)

**Authorization:** Admin only

**Events:** `slippage_tolerance_updated` with the previous and new basis-point values

**Errors:**
- `Unauthorized` - Caller is not admin
- `InvalidFee` - Slippage tolerance exceeds 10000

**Example:**
```rust
escrow_contract.update_slippage_tolerance(
    &admin_address,
    300 // 3% slippage tolerance
);
```

#### `set_volume_tiers`
Replace the volume-discount tier table used to compute sender fee discounts.
Each tier maps a sender-volume threshold (see `get_sender_volume`) to a discount
(in basis points) subtracted from the base platform fee. Tiers must be strictly
ascending by `volume_threshold` (no duplicates, no descending runs) and each
`discount_bps` must not exceed the max platform fee (1000 = 10%).

**Units:** `volume_threshold` is compared against the sender's **completed
settlement count** (`SenderVolume`, a `u32`), *not* against token amounts or
monetary value. A threshold of `1_000` means "after 1,000 completed
settlements", regardless of whether each settlement was worth 1 USDC or
1,000,000 USDC. See [`get_sender_volume`](#get_sender_volume) for the exact
increment rules and a worked example.

**Parameters:**
- `admin: Address` - Admin address
- `tiers: Vec<VolumeTier>` - Ordered list of `VolumeTier { volume_threshold: u32, discount_bps: u32 }`

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not admin
- `InvalidFee` - A tier has `discount_bps > 1000`, or thresholds are not strictly ascending (duplicate or descending)

**Events:** `volume_tiers_updated`

**Example:**
```rust
let mut tiers = Vec::new(&env);
tiers.push_back(&VolumeTier { volume_threshold: 0,      discount_bps: 0   });
tiers.push_back(&VolumeTier { volume_threshold: 1_000,  discount_bps: 100 });
tiers.push_back(&VolumeTier { volume_threshold: 10_000, discount_bps: 250 });
escrow_contract.set_volume_tiers(&admin_address, &tiers);
```

#### `set_paused`
Emergency circuit breaker. When paused, blocks every operation that creates a
new escrow or moves funds out of the contract.

**Parameters:**
- `admin: Address` - Admin address
- `paused: bool` - New pause state

**Authorization:** Admin only

**Blocked while paused:** `create_escrow`, `create_escrows_batch`,
`mark_holdback_escrow`, `release_escrow`, `refund_escrow`, `resolve_dispute`,
`resolve_dispute_split`, `release_holdback_escrow`, `reclaim_expired_escrow`
— each panics with `ProtocolPaused` (error code 11).

**Remains available while paused:** `freeze_funds` and `raise_dispute`
(neither moves funds — both only transition an escrow into the disputed
`Paused` state, so admins/the dispute contract can still flag a suspicious
escrow during an incident) and `sweep_untracked_balance` (already
restricted to admin-only, used for recovering stray token balances).

**Example:**
```rust
escrow_contract.set_paused(&admin_address, true);  // halt fund movement
escrow_contract.set_paused(&admin_address, false); // resume
```

#### `is_paused`
Returns the current protocol pause state.

**Parameters:** None

**Returns:** `bool`

### Escrow Lifecycle

#### `create_escrow`
Lock funds for a delivery.

**Parameters:**
- `sender: Address` - Sender funding the escrow
- `recipient: Address` - Delivery recipient
- `driver: Address` - Assigned driver
- `delivery_id: u64` - Unique delivery identifier
- `token: Address` - Token to lock
- `amount: i128` - Amount to lock

**Authorization:** Sender

**Errors:**
- `DuplicateDelivery` - Escrow already exists for this delivery_id
- `InsufficientFunds` - Sender balance too low

**Events:** `escrow_funded`

**Example:**
```rust
escrow_contract.create_escrow(
    &sender,
    &recipient,
    &driver,
    1u64,              // delivery_id
    &usdc_token,       // token address
    50_000_000i128     // 50 USDC (6 decimals)
);
```

#### `release_escrow`
Release funds to driver after successful delivery.

**Parameters:**
- `caller: Address` - Recipient or admin
- `delivery_id: u64` - Delivery identifier

**Authorization:** Recipient or Admin

**Errors:**
- `Unauthorized` - Caller not authorized
- `InvalidState` - Escrow not in Locked state
- `DeliveryNotFound` - No escrow for this delivery
- `InsufficientFunds` - Contract balance insufficient

**Events:** `escrow_released`

**State Changes:**
- Transfers (amount - platform_fee) to driver
- Transfers platform_fee to admin
- Sets escrow status to Released

**Example:**
```rust
escrow_contract.release_escrow(
    &recipient,
    1u64  // delivery_id
);
```

#### `refund_escrow`
Refund funds to the sender for an escrow that is still refundable.

**Parameters:**
- `caller: Address` - Sender or admin
- `delivery_id: u64` - Delivery identifier

**Authorization:**
- from `Locked`: sender or admin
- from `Holdback` or `Paused`: admin only
- from `Released`, `Refunded`, or `Split`: rejected with `InvalidState`

**Errors:**
- `Unauthorized` - Caller not authorized for that state
- `InvalidState` - Escrow not in `Locked`, `Paused`, or `Holdback`
- `DeliveryNotFound` - No escrow for this delivery
- `InsufficientFunds` - Contract balance insufficient

**Events:** `escrow_refunded`

**Reputation:** none. Reputation adjustments happen exclusively in
`dispute_resolution_contract`, which is the contract on the
`identity_reputation_contract` `AuthorizedContract` allowlist. This function
previously called `decrease_reputation` directly when refunding out of
`Holdback`, which reverted with `Unauthorized` because the escrow contract is
not on that allowlist — every Holdback refund was impossible and the escrow's
funds were permanently locked (Issue #468). A refund that reverses a
dispute-arbitrated Holdback escrow goes through
`resolve_dispute_refund_sender`, which applies the penalty itself.

**Example:**
```rust
// Locked escrow: sender may self-refund.
escrow_contract.refund_escrow(
    &sender,
    1u64  // delivery_id
);

// Disputed / holdback escrow: admin-only refund.
escrow_contract.refund_escrow(
    &admin,
    2u64  // delivery_id
);
```

#### `raise_dispute`
Pauses the escrow as part of a recorded dispute. **Not a user entry point** —
it is called by `delivery_contract::raise_dispute` while
`dispute_resolution_contract::raise_dispute` is recording the `DisputeCase`, and
can also be driven directly by the dispute contract.

**Parameters:**
- `caller: Address` - Must be the configured `dispute_resolution_contract`
- `delivery_id: u64` - Delivery identifier

**Authorization:** the configured `dispute_resolution_contract` only, set via
`set_dispute_resolution_contract` (Issue #445). Previously the sender,
recipient, or driver could pause the escrow directly, orphaning the funds with
no resolvable dispute case.

**Errors:**
- `NotInitialized` - No dispute contract configured
- `Unauthorized` - Caller is not the configured dispute contract
- `InvalidState` - Escrow not in Locked or Holdback state

**Events:** `delivery_disputed`

**State Changes:**
- Sets escrow status to Paused
- Records dispute initiator and timestamp

#### `freeze_funds`
Move a `Locked` or `Holdback` escrow into the disputed `Paused` state without
moving any funds. This is the escrow-side counterpart of `raise_dispute`,
restricted to the configured dispute-resolution contract so only the dispute
machinery can trigger it.

**Parameters:**
- `caller: Address` - Must equal the configured dispute-resolution contract
- `delivery_id: u64` - Delivery identifier

**Authorization:** The configured dispute-resolution contract only

**Returns:** None

**Errors:**
- `Unauthorized` - `caller` is not the configured dispute-resolution contract
- `NotInitialized` - No dispute-resolution contract has been configured
- `InvalidState` - Escrow is `Released`, `Refunded` or `Split`; funds are
  already gone so freezing them would leave the dispute contract with an
  unresolvable `DisputeCase`
- `DeliveryNotFound` - No escrow exists for `delivery_id`

**Events:** `funds_frozen` — `(caller, timestamp)`

**Notes:**
- Freezing an already-`Paused` escrow is a documented, safe no-op. The dispute
  path can legitimately reach `Paused` twice (`Delivered → Disputed` after a
  direct `raise_dispute` already froze the escrow), and a second freeze must
  not revert the surrounding dispute transaction.
- Deliberately **not** gated on the protocol pause: it never transfers funds, so
  a suspicious escrow can still be frozen while the protocol is halted for an
  unrelated incident.
- A frozen escrow falls back to admin arbitration — it is excluded from
  `release_expired_holdback`, which only accepts `Holdback`.

#### `resolve_dispute`
Admin resolution: release to driver or refund to sender.

**Parameters:**
- `caller: Address` - Admin address
- `delivery_id: u64` - Delivery identifier
- `release_to_driver: bool` - true = release, false = refund

**Authorization:** Admin only

For escrows of at least 1,000,000 raw token units, direct admin calls are
rejected; high-value verdicts must go through `dispute_resolution_contract`
and receive approval from two distinct mediators.

**Errors:**
- `Unauthorized` - Caller not admin
- `InvalidState` - Escrow not in Paused state

**Events:** `dispute_resolved`, `escrow_released` or `escrow_refunded`

**Example:**
```rust
escrow_contract.resolve_dispute(
    &admin,
    1u64,   // delivery_id
    true    // true = release to driver
);
```

#### `resolve_dispute_split`
Admin resolution: split funds between sender and driver.

**Parameters:**
- `caller: Address` - Admin address
- `delivery_id: u64` - Delivery identifier
- `sender_share_bps: u32` - Sender's share in basis points (0-10000)

**Authorization:** Admin only

For escrows of at least 1,000,000 raw token units, direct admin calls are
rejected; high-value verdicts must go through `dispute_resolution_contract`
and receive approval from two distinct mediators.

**Errors:**
- `Unauthorized` - Caller not admin
- `InvalidState` - Escrow not in Paused state
- `InvalidFee` - sender_share_bps > 10000

**Events:** `dispute_resolved`

**Example:**
```rust
escrow_contract.resolve_dispute_split(
    &admin,
    1u64,    // delivery_id
    6000     // 60% to sender, 40% to driver
);
```

#### `mark_holdback_escrow`
Transition a `Locked` escrow into `Holdback` after the recipient has confirmed delivery.

This is called automatically by `delivery_contract::confirm_delivery` — the escrow is
not released immediately; instead it enters a short holdback window so the recipient
may still raise a dispute before the driver collects the funds.

**Parameters:**
- `caller: Address` - Recipient (must sign)
- `delivery_id: u64` - Delivery identifier

**Authorization:** Recipient only

**Errors:**
- `Unauthorized` - Caller is not the recipient
- `InvalidState` - Escrow is not in `Locked` state

**Events:** `escrow_holdback_marked`

**State Changes:**
- Sets escrow status to `Holdback`
- Records `holdback_started_at` timestamp (used by `release_expired_holdback`)

**Example:**
```rust
escrow_contract.mark_holdback_escrow(&recipient, &delivery_id);
```

#### `release_holdback_escrow`
Release a `Holdback` escrow to the driver. Called by the recipient once they are
satisfied, or by an admin as a recovery path.

**Parameters:**
- `caller: Address` - Recipient or admin
- `delivery_id: u64` - Delivery identifier

**Authorization:** Recipient or Admin

**Errors:**
- `Unauthorized` - Caller is not the recipient or admin
- `InvalidState` - Escrow is not in `Holdback` state
- `InsufficientFunds` - Contract balance is insufficient

**Events:** `escrow_released`

**State Changes:**
- Transfers `(amount − platform_fee)` to driver (or fleet treasury if fleet-linked)
- Transfers `platform_fee` to admin
- Sets escrow status to `Released`

**Example:**
```rust
escrow_contract.release_holdback_escrow(&recipient, &delivery_id);
```

#### `release_expired_holdback`
Permissionless counterpart to `release_holdback_escrow`. Once an escrow has sat in
`Holdback` for at least `get_holdback_window()` seconds since `mark_holdback_escrow`
set `holdback_started_at`, **anyone** may call this to settle it to the driver.

Without this escape hatch, a non-responsive recipient who never calls
`release_holdback_escrow` (and raises no dispute) could strand the driver's funds in
`Holdback` indefinitely, since the only other exits require recipient or admin action.
(Issue #192)

A `Paused` escrow (frozen via `freeze_funds` / `raise_dispute`) is unaffected — this
function only accepts `Holdback`; a frozen escrow remains under admin arbitration.

**Parameters:**
- `delivery_id: u64` - Delivery identifier

**Authorization:** Permissionless (any caller)

**Errors:**
- `InvalidState` - Escrow is not in `Holdback`, or `holdback_started_at` is missing
- `TimelockNotElapsed` - The holdback window has not yet expired
- `InsufficientFunds` - Contract balance is insufficient

**Events:** `holdback_expired_released`

**State Changes:**
- Same as `release_holdback_escrow`: transfers funds to driver, fee to admin,
  sets status to `Released`

**Example:**
```rust
// After the holdback window has passed, anyone may call:
escrow_contract.release_expired_holdback(&delivery_id);
```

#### `set_holdback_window`
Admin-only configuration: set the holdback window (in seconds) that must elapse
before `release_expired_holdback` may be called.

The window must be between `MIN_HOLDBACK_WINDOW_SECONDS` (86 400 s = 1 day) and
`MAX_HOLDBACK_WINDOW_SECONDS` (31 536 000 s = 1 year), inclusive. The minimum
guarantees the recipient has a realistic opportunity to either release the escrow
or raise a dispute before the driver can claim it unilaterally; the maximum
prevents impractically long release timelines. The default when no value has
been set is `DEFAULT_HOLDBACK_WINDOW_SECONDS` (259 200 s = 3 days).

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `new_window_seconds: u64` - New holdback window in seconds (must be between 86 400 and 31 536 000, inclusive)

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not the stored admin
- `InvalidState` - `new_window_seconds` is outside the permitted range of 86 400–31 536 000 seconds

**Events:** `holdback_window_updated`

**State Changes:**
- Stores the new holdback window in instance storage
- Extends instance TTL

**Example:**
```rust
// Set a 5-day holdback window:
escrow_contract.set_holdback_window(
    &admin_address,
    5 * 24 * 60 * 60  // 432_000 seconds
);
```

#### `get_holdback_window`
Return the currently configured holdback window in seconds, falling back to
`DEFAULT_HOLDBACK_WINDOW_SECONDS` (259 200 s = 3 days) if no value has been set by
`set_holdback_window`.

**Parameters:** None

**Returns:** `u64` — holdback window in seconds

**Example:**
```rust
let window: u64 = escrow_contract.get_holdback_window();
```

#### `reclaim_expired_escrow`
Permissionless reclaim of an escrow whose expiry has passed, refunding the
original sender. This is the safety valve for a `Locked` escrow whose driver
never completed the delivery and whose recipient never raised a dispute.

**Parameters:**
- `delivery_id: u64` - Delivery identifier

**Authorization:** None required — anyone may call this

**Returns:** None

**Errors:**
- `ProtocolPaused` - The protocol is paused
- `DeliveryNotFound` - No escrow exists for `delivery_id`
- `InvalidState` - Escrow is not in `Locked` state, or the expiry has not yet
  passed, or the escrow has no `expires_at` set
- `InsufficientFunds` - The contract's token balance cannot cover the refund,
  or the recorded total locked exceeds the contract balance

**Events:** `escrow_refunded`

**State Changes:**
- Sets escrow status to `Refunded`
- Decrements the token's total locked amount
- Transfers the full escrowed amount back to the sender

**Notes:**
- Only `Locked` escrows are reclaimable. A `Holdback` escrow exits through
  [`release_holdback_escrow`](#release_holdback_escrow) or
  [`release_expired_holdback`](#release_expired_holdback); `Paused` escrows
  wait for admin dispute arbitration.
- To reclaim an escrow and cancel the matching delivery in one call, use
  `delivery_contract::reclaim_delivery_expired_escrow` instead.

**Example:**
```rust
// Anyone can reclaim once the escrow has expired.
escrow_contract.reclaim_expired_escrow(&delivery_id);
```

### Query Functions

#### `get_admin`
Returns current admin address.

**Returns:** `Address`

#### `get_token`
Returns configured token address.

**Returns:** `Address`

#### `get_platform_fee`
Returns current platform fee in basis points.

**Returns:** `u32`

#### `get_protocol_version`
Returns protocol version number.

**Returns:** `u32`

#### `get_settlement_contract`
Returns settlement contract address if configured.

**Returns:** `Option<Address>`

#### `get_pending_settlement_contract`
Returns the pending (timelocked) settlement-contract change, if any, so
off-chain clients can display the upcoming payout-routing change during its
3-day timelock window. See [`set_settlement_contract`](#set_settlement_contract),
[`confirm_settlement_contract`](#confirm_settlement_contract), and
[`clear_settlement_contract`](#clear_settlement_contract) for the full timelock
trio. Returns `None` when no change is pending.

**Returns:** `Option<PendingSettlementContract>` — `{ settlement_contract: Address, activates_at: u64 }`

#### `get_fleet_management_contract`
Returns the configured fleet-management contract address, or `None` if none is
set or it has been cleared with `clear_fleet_management_contract`.

**Returns:** `Option<Address>`

#### `get_dispute_resolution_contract`
Returns the configured dispute-resolution contract address, or `None` if none
is set.

**Returns:** `Option<Address>`

#### `get_identity_contract`
Returns the configured identity/reputation contract address, or `None` if none
is set. The escrow contract uses it to resolve the identity of escrow
participants during dispute and settlement flows.

**Parameters:** None

**Returns:** `Option<Address>`

#### `get_slippage_tolerance`
Returns the current slippage tolerance in basis points (default 500 = 5%) used
when settlement swaps are executed.

**Returns:** `u32`

#### `get_total_locked`
Returns the total amount of `token` currently locked across all escrows. This
is the key metric referenced by `docs/MONITORING.md` and the basis for
`get_untracked_balance` / `sweep_untracked_balance`.

**Parameters:**
- `token: Address` - The token to query

**Returns:** `i128`

#### `get_sender_volume`
Returns the sender's **completed-settlement count** — a `u32` counter, starting
at `0`, that is incremented by exactly **one** each time a settlement for that
sender completes successfully. It is used to select the applicable
volume-discount tier from [`get_volume_tiers`](#get_volume_tiers). Returns `0`
for a sender with no completed settlements yet.

**Parameters:**
- `sender: Address` - Sender address

**Returns:** `u32` — number of completed settlements (transaction count)

**Units — what the counter is *not*:**
- It is **not** a token amount and **not** a monetary value. The escrowed
  `amount` (an `i128` in raw token units) is a completely separate quantity.
- A single 1,000,000-unit escrow increments the counter by `1`, exactly like a
  single 1-unit escrow. Ten 1-unit escrows increment it by `10`.
- Consequently, tier thresholds are expressed in *settlement counts*: a tier at
  `volume_threshold: 1_000` is reached on the sender's 1,000th completed
  settlement, not when cumulative value reaches 1,000 tokens.

**Settlement paths that increment the counter** (each successful payout of a
sender's escrow adds exactly `1`):
- `release_escrow` — direct release to the driver
- `release_holdback_escrow` — recipient- or admin-driven holdback release
- `release_expired_holdback` — permissionless release after the holdback window
- `resolve_dispute` with `release_to_driver = true` — dispute resolved in the
  driver's favour
- `resolve_dispute_split` — dispute split; the sender's escrow is settled, so
  the counter advances by one

Refunds (`refund_escrow`, `reclaim_expired_escrow`) and dispute verdicts that
return funds to the sender do **not** increment the counter — no payout was
executed.

**Worked example — when a threshold starts affecting fees:**

Assume the base platform fee is `250` bps (2.5%) and the tier table is:

| `volume_threshold` | `discount_bps` | Effective fee |
|--------------------|----------------|---------------|
| `0`                | `0`            | 250 bps (2.5%) |
| `1_000`            | `100`          | 150 bps (1.5%) |
| `10_000`           | `250`          | 0 bps (0%)     |

A sender starts with `get_sender_volume(sender) == 0` and pays the 250 bps base
fee. After 999 completed settlements the counter reads `999`, which is still
below the `1_000` threshold, so the 1,000th settlement is **still charged the
base 250 bps fee** — the counter is read before the settlement is applied. The
counter becomes `1_000` once that settlement completes, so the **1,001st**
settlement is the first one charged the discounted 150 bps fee.

```rust
// Before the 1,000th settlement:
assert_eq!(escrow_contract.get_sender_volume(&sender), 999);
// ... the 1,000th settlement executes at the base 250 bps fee ...
assert_eq!(escrow_contract.get_sender_volume(&sender), 1_000);
// The 1,001st settlement is the first to receive the 100 bps discount.
```

**Distinction from escrow amount:** `EscrowRecord.amount` records *how much
value* is locked for one delivery; `get_sender_volume` records *how many*
settlements that sender has completed. The two are independent — a sender with
one large escrow and a sender with one tiny escrow both have a volume of `1`.

#### `get_volume_tiers`
Returns the configured volume-discount tier table as an ordered list of
`VolumeTier { volume_threshold, discount_bps }`. Returns an empty `Vec` if none
has been set.

**Returns:** `Vec<VolumeTier>`

#### `get_escrow`
Retrieve full escrow record.

**Parameters:**
- `delivery_id: u64` - Delivery identifier

**Returns:** `EscrowRecord`

**Errors:**
- `DeliveryNotFound` - No escrow for this delivery

#### `has_escrow`
Check whether an escrow record exists for a delivery without panicking (Issue #312).

**Parameters:**
- `delivery_id: u64` - Delivery identifier

**Returns:** `bool` — `true` if a record exists, `false` otherwise

**Authorization:** None required

**Notes:**
- Never panics for an unknown ID — use this to guard calls to `get_escrow` when
  the caller is not certain the escrow was created.
- `get_escrow` behavior is unchanged: it still panics with `DeliveryNotFound` for
  missing records.

#### `create_escrows_batch`
Create multiple escrows in a single transaction (up to 100 per batch). Enforces
the same token and amount validation as `create_escrow`.

**Parameters:**
- `sender: Address` - Sender funding all escrows
- `recipient: Address` - Delivery recipient (shared for all)
- `token: Address` - Token for all escrows; must match the protocol-configured token
- `escrow_list: Vec<(u64, Address, i128, Option<u64>)>` — tuples of (delivery_id, driver, amount, fleet_id)

**Authorization:** Sender

**Returns:** `u32` — count of escrows created

**Errors:**
- `InvalidToken` - Token does not match the protocol-configured token
- `InvalidAmount` - Any element's amount is not positive
- `DuplicateDelivery` - Escrow already exists for any delivery_id
- `BatchTooLarge` - Batch size exceeds 100

**Events:** `escrow_funded` (once per escrow)

> **IMPORTANT — Integration Requirement:** This function is designed to pair with `delivery_contract::create_deliveries_batch`. The delivery IDs passed in `escrow_list` must have been created by `create_deliveries_batch` first. Call this function after receiving delivery IDs from the batch delivery creation, passing (delivery_id, driver, amount, fleet_id) tuples for each delivery that needs escrow backing.

#### `get_escrows_by_sender`
Get all escrow delivery IDs initiated by a sender.

**Parameters:**
- `sender: Address` - Sender address

**Returns:** `Vec<u64>` — list of delivery IDs

#### `get_escrows_by_recipient`
Get all escrow delivery IDs for a recipient.

**Parameters:**
- `recipient: Address` - Recipient address

**Returns:** `Vec<u64>` — list of delivery IDs

#### `get_escrows_by_driver`
Get all escrow delivery IDs assigned to a driver.

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `Vec<u64>` — list of delivery IDs
#### `get_escrows_page`
Paginated enumeration across all three escrow indexes. This is the general form
behind `get_escrows_by_sender` / `get_escrows_by_recipient` /
`get_escrows_by_driver`; those three are equivalent to calling this with
`offset = 0` and `limit = 100`.

**Parameters:**
- `owner: Address` - The sender, recipient or driver whose index is read
- `kind: u32` - Index selector: `0` = sender, `1` = recipient, `2` = driver
- `offset: u32` - Zero-based index of the first record to return
- `limit: u32` - Maximum records to return; silently clamped to `100`

**Authorization:** None required

**Returns:** `Vec<u64>` — list of delivery IDs, empty when `offset` is past the
end of the index

**Errors:** None — an unknown owner or out-of-range `offset` yields an empty
vector rather than panicking

**Example:**
```rust
// Second page of 25 escrows for a recipient.
let page: Vec<u64> = escrow_contract.get_escrows_page(&recipient, &1, &25, &25);
```

#### `get_untracked_balance`
Read-only view of the amount of `token` held by the contract that is **not**
backed by any escrow record, without performing a sweep.

Untracked balance = contract token balance − `get_total_locked`. Returns `0`
when the balance is less than or equal to `total_locked`, meaning there is
nothing to sweep.

**Parameters:**
- `token: Address` - The token to inspect

**Authorization:** None required

**Returns:** `i128` — the untracked amount, `0` when nothing is untracked

**Notes:**
- Use this to verify the amount before calling
  [`sweep_untracked_balance`](#sweep_untracked_balance), and to monitor
  contract solvency — a persistently non-zero value indicates funds
  misclassified by an earlier migration or upgrade (Issue #188).
- This is a monitoring primitive only; it moves no funds.

**Example:**
```rust
let untracked: i128 = escrow_contract.get_untracked_balance(&token_address);
```

#### `sweep_untracked_balance`
Admin-only sweep of the untracked `token` balance to a treasury wallet. The
amount transferred is `contract balance − get_total_locked`; escrows still
tracked by the contract are untouched.

**Parameters:**
- `admin: Address` - Contract admin; must authorise the transaction
- `token: Address` - Token whose untracked balance is swept
- `recipient: Address` - Treasury wallet receiving the swept funds

**Authorization:** Admin only

**Returns:** `i128` — the amount swept, or `0` when the contract holds nothing
beyond its tracked escrows (in which case no transfer occurs)

**Errors:**
- `Unauthorized` - `admin` is not the contract admin
- `ProtocolPaused` - The protocol is paused; sweeping is unavailable

**Events:** `untracked_balance_swept` — `(token, amount_swept, recipient)`

**Notes:**
- Always confirm the amount with
  [`get_untracked_balance`](#get_untracked_balance) first; the sweep is
  irreversible.
- A `0` return is a successful no-op, not an error.

**Example:**
```rust
let swept: i128 = escrow_contract.sweep_untracked_balance(
    &admin_address,
    &token_address,
    &treasury_address
);
```



---

## Delivery Contract

Manages delivery lifecycle and logistics metadata.

### Initialization

#### `init`
Initialize delivery contract.

**Parameters:**
- `admin: Address` - Admin account
- `escrow_contract: Address` - Escrow contract reference

**Authorization:** Contract deployer

### Delivery Operations

#### `create_delivery`
Create a new delivery request.

**Parameters:**
- `sender: Address` - Sender creating delivery
- `recipient: Address` - Delivery recipient
- `metadata: DeliveryMetadata` - Logistics details

**Authorization:** Sender

**Returns:** `DeliveryId`

**Validation:** `origin` and `destination` must each contain 2–256 bytes.

**Events:** `delivery_created`

**State Changes:**
- Increments delivery counter
- Stores delivery record with Pending status
- Sets creation timestamp

**Example:**
```rust
use shared_types::{DeliveryMetadata, CargoDescriptor, CargoCategory};

let metadata = DeliveryMetadata {
    delivery_id: 1,
    origin: String::from_str(&env, "New York"),
    destination: String::from_str(&env, "Los Angeles"),
    cargo_description: CargoDescriptor {
        weight_grams: 50000,
        category: CargoCategory::Electronics,
        fragile: true,
    },
    created_at: env.ledger().timestamp(),
    estimated_delivery: env.ledger().timestamp() + 86400 * 3,
};

let delivery_id = delivery_contract.create_delivery(
    &sender,
    &recipient,
    &metadata
);
```

#### `assign_driver`
Assign a driver to a delivery.

**Parameters:**
- `caller: Address` - Admin or the driver self-assigning
- `delivery_id: DeliveryId` - Delivery identifier
- `driver: Address` - Driver to assign

**Authorization:** Admin or Driver (self-assignment)

**Errors:**
- `NotAuthorized` - Caller not admin or driver
- `DeliveryNotFound` - Invalid delivery_id
- `InvalidState` - Delivery not in Pending state
- `ProviderNotFound` - KYC enforcement enabled, identity contract configured, and the driver has no profile
- `Unauthorized` - KYC enforcement enabled and `driver.kyc_verified` is `false`

**Events:** `driver_assigned`

**State Changes:**
- Sets delivery.driver to specified address
- Updates status to Active

**KYC Gate (Issue #314):**
When `require_kyc` is `true` (set via `set_require_kyc`) **and** the identity
contract is configured, `assign_driver` cross-calls
`identity_reputation_contract::has_driver_profile` and
`get_driver_profile` to confirm the driver exists and has `kyc_verified = true`.
The gate is silently skipped when no identity contract is configured, so
deployments that have not wired one up continue to work even with the flag set.
The default is `false` (gate disabled), preserving all existing flows.

**Example:**
```rust
delivery_contract.assign_driver(
    &admin,
    &delivery_id,
    &driver
);
```

#### `set_require_kyc`
Enable or disable the KYC gate on `assign_driver` (Issue #314).

**Parameters:**
- `admin: Address` - Admin address
- `required: bool` - `true` to enable KYC enforcement, `false` to disable

**Authorization:** Admin only

**Events:** `require_kyc_updated`

**Notes:**
- Default is `false` (enforcement disabled).  Existing flows are unaffected
  until an admin explicitly enables this.
- The gate is silently skipped when no identity contract is configured,
  even when `required` is `true`.

#### `get_require_kyc`
Return the current KYC-enforcement setting (Issue #314).

**Parameters:** None

**Returns:** `bool` — `true` if `assign_driver` enforces KYC verification

**Authorization:** None required

#### `mark_in_transit`
Driver marks delivery as actively in transit.

**Parameters:**
- `driver: Address` - Driver address
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Assigned driver only

**Errors:**
- `NotAuthorized` - Caller is not assigned driver
- `InvalidState` - Delivery not in Active state

**Events:** `DeliveryInTransit`

**State Changes:**
- Updates status to InTransit
- Records transit_started_at timestamp

**Example:**
```rust
delivery_contract.mark_in_transit(&driver, &delivery_id);
```

#### `confirm_delivery`
Recipient confirms successful delivery.

**Parameters:**
- `recipient: Address` - Recipient address
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Recipient only

**Errors:**
- `NotAuthorized` - Caller is not recipient
- `InvalidState` - Delivery not in InTransit state
- `EscrowNotConfigured` - Escrow contract not set

**Events:** `delivery_confirmed`

**State Changes:**
- Updates status to Delivered
- Records delivered_at timestamp
- Calls escrow_contract.release_escrow
- Increments driver's deliveries_completed
- Increases driver's reputation_score

**Example:**
```rust
delivery_contract.confirm_delivery(&recipient, &delivery_id);
```

#### `cancel_delivery`
Sender cancels a delivery.

**Parameters:**
- `sender: Address` - Sender address
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Sender only

**Errors:**
- `NotAuthorized` - Caller is not sender
- `InvalidState` - Invalid state transition

**Events:** `delivery_cancelled`

**State Changes:**
- Updates status to Cancelled
- Calls escrow_contract.refund_escrow

**Example:**
```rust
delivery_contract.cancel_delivery(&sender, &delivery_id);
```

#### `raise_dispute`
Records a dispute and pauses the escrow. **Not a user entry point** — it is
called exclusively by `dispute_resolution_contract::raise_dispute`, which
authenticates the human party and creates the `DisputeCase` first.

**Parameters:**
- `caller: Address` - Must be the configured `dispute_resolution_contract`
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** the configured `dispute_resolution_contract` only, set via
`set_dispute_resolution_contract` (Issue #444).

**Errors:**
- `NotInitialized` - No dispute contract configured
- `Unauthorized` - Caller is not the configured dispute contract
- `InvalidState` - Cannot transition to Disputed
- `ProtocolPaused` - The escrow contract reports a protocol-wide pause

**Events:** `delivery_disputed`

**State Changes:**
- Updates status to Disputed
- Calls escrow_contract.raise_dispute to pause funds

**Example:**
```rust
delivery_contract.raise_dispute(&dispute_contract_address, &delivery_id);
```

#### `reclaim_delivery_expired_escrow`
Permissionless entry point that reclaims an expired escrow **and** transitions
the delivery to `Cancelled` in a single transaction, keeping both records
synchronised.

**Parameters:**
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** None required — anyone may call this

**Returns:** None

**Errors:**
- `DeliveryNotFound` - No delivery exists for `delivery_id`
- `InvalidState` - Delivery is not in a state from which `Cancelled` is a legal
  transition (`Pending`, `Active` or `InTransit`)
- `NotInitialized` - No escrow contract has been configured
- Plus every error raised by `escrow_contract::reclaim_expired_escrow`, which
  is called first: `InvalidState` (escrow not `Locked` or not yet expired) and
  `ProtocolPaused`

**Events:** `delivery_cancelled`

**State Changes:**
- Calls `escrow_contract::reclaim_expired_escrow`, refunding the sender
- Updates delivery status to `Cancelled`

**Notes:**
- The escrow call runs **before** the local status write. If it reverts, the
  delivery record is left untouched, so a failed reclaim never desynchronises
  the two contracts.
- `InTransit → Cancelled` is a legal transition specifically so an in-transit
  delivery whose escrow expired can be cleaned up (Issue #300).
- After a successful call, `get_combined_state` reports `Cancelled` +
  `Refunded`.

**Example:**
```rust
// Anyone can clean up after an expired, in-transit delivery.
delivery_contract.reclaim_delivery_expired_escrow(&delivery_id);
```

#### `set_escrow_contract`
Point the delivery contract at the escrow contract it should call. Unlike the
escrow address supplied to `init`, this may be re-pointed later, which is how
a redeployed escrow contract is adopted without redeploying deliveries. This
call proposes a new address; the active address changes only after three days
and a separate `confirm_escrow_contract` call.

**Parameters:**
- `admin: Address` - Admin address
- `escrow_contract: Address` - Address of the escrow contract to use

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin

**Events:** `escrow_contract_change_proposed`; confirmation emits the existing
escrow-update event.

#### `confirm_escrow_contract`
Apply the pending escrow contract after its three-day review period.

**Parameters:** none

**Authorization:** Permissionless after the proposal's activation time

**Notes:**
- Existing escrows are unaffected; only the address used for future
  cross-contract calls changes.
- Read the current value back with
  [`get_escrow_contract`](#get_escrow_contract).

**Example:**
```rust
delivery_contract.set_escrow_contract(&admin, &escrow_address);
```

#### `validate_transition`
Pure helper that reports whether a delivery status transition is permitted by
the protocol state machine. It moves no state and is not an on-chain entry
point — it is exported for off-chain simulation and for internal use by the
state-mutating functions.

**Parameters:**
- `from: DeliveryStatus` - Current status
- `to: DeliveryStatus` - Requested next status

**Returns:** `Result<(), FaniLabError>` — `Ok(())` when the transition is legal,
`Err(FaniLabError::InvalidState)` otherwise

**Allowed transitions:**

| From | To |
|------|----|
| `Pending` | `Active`, `Cancelled` |
| `Active` | `InTransit`, `Disputed`, `Cancelled` |
| `InTransit` | `Delivered`, `Disputed`, `Cancelled` |
| `Delivered` | `Disputed` |
| `Disputed` | `Delivered` (only via dispute resolution) |
| `Disputed` | `Resolved` (dispute resolution applies a refund, payout, or split) |
| `Cancelled`, `Resolved` | none (terminal) |

**Example:**
```rust
use delivery_contract::validate_transition;
use shared_types::DeliveryStatus;

// Ok(()) — the transition is permitted.
let permitted = validate_transition(DeliveryStatus::Active, DeliveryStatus::InTransit);
```

### Query Functions

#### `get_delivery`
Retrieve full delivery record.

**Parameters:**
- `delivery_id: DeliveryId` - Delivery identifier

**Returns:** `DeliveryRecord`

**Errors:**
- `DeliveryNotFound` - Invalid delivery_id

#### `update_delivery_metadata`
Update a delivery's metadata while it is still `Pending` and only by the original sender.

**Parameters:**
- `sender: Address` - Original sender of the delivery
- `delivery_id: DeliveryId` - Delivery identifier
- `metadata: DeliveryMetadata` - Replacement metadata payload

**Authorization:** Sender only

**Errors:**
- `Unauthorized` - Caller is not the sender
- `InvalidState` - Delivery is not `Pending`
- `InvalidMetadata` - The replacement metadata fails validation, including when
  `origin` or `destination` is shorter than 2 bytes or longer than 256 bytes
- `DeliveryNotFound` - No delivery exists for this ID

**Events:** `delivery_metadata_updated`

#### `get_combined_state`
Return the delivery record, escrow record, and a synchronization flag for the same delivery ID.

**Parameters:**
- `delivery_id: DeliveryId` - Delivery identifier

**Returns:** `(DeliveryRecord, EscrowRecord, bool)`

**Semantics:**
- `true` means the delivery and escrow states match the protocol invariants
- `false` indicates a mismatch such as a `Disputed` delivery with a non-paused escrow or a `Cancelled` delivery whose escrow is not `Refunded`

**Examples of synchronized pairs:**
- `Pending` ↔ `Locked`
- `Active` ↔ `Locked`
- `InTransit` ↔ `Locked`
- `Delivered` ↔ `Holdback` or `Released`
- `Disputed` ↔ `Paused`
- `Resolved` ↔ `Refunded`, `Released`, or `Split`
- `Cancelled` ↔ `Refunded`

#### `create_deliveries_batch`
Create multiple deliveries in a single transaction (up to 100 per batch).

**Parameters:**
- `sender: Address` - Sender creating all deliveries
- `recipient: Address` - Recipient for all deliveries (shared)
- `metadata_list: Vec<DeliveryMetadata>` — delivery metadata for each delivery

**Authorization:** Sender

**Returns:** `Vec<DeliveryId>` — list of created delivery IDs

**Errors:**
- `BatchTooLarge` - Metadata list exceeds 100 items

**Events:** `delivery_created` (once per delivery)

**State Changes:**
- Increments delivery counter for each delivery
- Stores delivery records with Pending status
- Updates secondary indexes for sender and recipient

> **IMPORTANT — Integration Requirement:** This function creates delivery records only; it does NOT create escrows. Escrow creation must be performed as a separate operation using `escrow_contract::create_escrows_batch`. The two operations must be paired in sequence:
>
> 1. Call `create_deliveries_batch` → returns `Vec<DeliveryId>`
> 2. Call `escrow_contract::create_escrows_batch` with the returned delivery IDs and (driver, amount) pairs
>
> Deliveries without escrows will fail at driver assignment or confirmation stages with `DeliveryNotFound` errors. The ordering constraint exists because delivery IDs must be known before escrows can reference them.

#### `get_deliveries_by_sender`
Get all delivery IDs initiated by a sender.

**Parameters:**
- `sender: Address` - Sender address

**Returns:** `Vec<DeliveryId>` — list of delivery IDs

#### `get_deliveries_by_recipient`
Get all delivery IDs with a specific recipient.

**Parameters:**
- `recipient: Address` - Recipient address

**Returns:** `Vec<DeliveryId>` — list of delivery IDs

#### `get_deliveries_page`
Paginated enumeration across all three delivery indexes. This is the general
form behind `get_deliveries_by_sender` / `get_deliveries_by_recipient` /
`get_deliveries_by_driver`; those three are equivalent to calling this with
`offset = 0` and `limit = 100`.

**Parameters:**
- `owner: Address` - The sender, recipient or driver whose index is read
- `kind: u32` - Index selector: `0` = sender, `1` = recipient, `2` = driver
- `offset: u32` - Zero-based index of the first record to return
- `limit: u32` - Maximum records to return; silently clamped to `100`

**Authorization:** None required

**Returns:** `Vec<DeliveryId>` — list of delivery IDs, empty when `offset` is
past the end of the index

**Errors:** None — an unknown owner or out-of-range `offset` yields an empty
vector rather than panicking

**Example:**
```rust
// Second page of 50 deliveries assigned to a driver.
let page: Vec<DeliveryId> =
    delivery_contract.get_deliveries_page(&driver, &2, &50, &50);
```

#### `get_driver_profile`
Get driver statistics and reputation.

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `DriverProfile`

#### `get_escrow_contract`
Return the escrow_contract address this delivery_contract was initialised with.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Contract has not been initialized

#### `get_identity_reputation_contract`
Return the configured identity_reputation_contract address, if any.

**Returns:** `Option<Address>`

---

## Dispute Resolution Contract

Handles the full lifecycle of delivery disputes — evidence submission, resolution
verdicts, and cross-contract calls to freeze/release escrow funds and penalise
driver reputation.

### Types

#### `DisputeStatus`
```rust
pub enum DisputeStatus {
    Open,             // Dispute raised, awaiting admin verdict
    ResolvedRefund,   // Admin resolved: funds returned to sender
    ResolvedPayout,   // Admin resolved: funds released to driver
    Split,            // Admin resolved: funds split between parties
}
```

#### `EvidenceEntry`
```rust
pub struct EvidenceEntry {
    pub submitter: Address,     // Party that submitted this hash
    pub hash:      BytesN<32>,  // SHA-256 hash of the evidence document/image
}
```

#### `DisputeCase`
```rust
pub struct DisputeCase {
    pub delivery_id:     DeliveryId,
    pub status:          DisputeStatus,
    pub raised_at:       u64,
    pub raised_by:       Address,
    pub evidence_hashes: Vec<EvidenceEntry>,  // recorded with the submitting party
    pub resolved_at:     Option<u64>,
    pub resolved_by:     Option<Address>,
}
```

### Initialization

#### `init`
Initialize the dispute resolution contract.

**Parameters:**
- `admin: Address` - Initial admin address
- `delivery_contract: Address` - Address of the delivery contract
- `escrow_contract: Address` - Address of the escrow contract
- `dispute_time_limit: u64` - Seconds after delivery within which a dispute may be raised (1 day to 365 days)
- `dispute_resolution_limit: u64` - Seconds a dispute may stay `Open` before any party may `force_resolve_dispute` (1 day to 365 days)

**Authorization:** Contract deployer

**Errors:**
- `AlreadyInitialized` - Contract has already been initialized
- `InvalidState` - Either dispute window is outside the 1-day to 365-day range

### Admin Operations

#### `add_admin`
Propose or confirm adding a mediator. The first current admin call creates a
pending proposal; a different current admin must call `add_admin` with the
same nominee to approve it. During initial bootstrap, the nominated admin
instead calls `accept_admin` to confirm the first addition.

**Parameters:**
- `caller: Address` - Current admin
- `new_admin: Address` - Address to promote

**Authorization:** Existing admin; approval must come from two distinct current admins except for the nominee-confirmed bootstrap

**Errors:**
- `Unauthorized` - Caller is not an admin
- `LimitExceeded` - The admin roster already holds `MAX_ADMINS` (50) entries
- `InvalidState` - The same admin attempts to approve their own proposal, or the nominee is already an admin

**Example:**
```rust
dispute_contract.add_admin(&first_admin, &new_admin); // proposal
dispute_contract.add_admin(&second_admin, &new_admin); // confirmation
```

#### `accept_admin`
Confirm a first additional mediator during initial bootstrap. The nominee must
authorize the call, and this path is available only while the original admin
is the sole current admin.

```rust
dispute_contract.add_admin(&initial_admin, &new_admin);
dispute_contract.accept_admin(&new_admin);
```

#### `remove_admin`
Propose or confirm removing a mediator. A different current admin must confirm
the same removal using a second `remove_admin` call.

**Parameters:**
- `caller: Address` - Current admin performing the removal
- `old_admin: Address` - Address to demote

**Authorization:** Two distinct current admins

**Errors:**
- `Unauthorized` - Caller is not an admin
- `InvalidState` - The target is not an admin, the final admin would be removed, or the same admin attempts to approve their own proposal

**Example:**
```rust
dispute_contract.remove_admin(&first_admin, &old_admin); // proposal
dispute_contract.remove_admin(&second_admin, &old_admin); // confirmation
```

#### `set_identity_reputation_contract`
Configure the identity/reputation contract address used for reputation penalties.

**Parameters:**
- `caller: Address` - Admin address
- `reputation_contract: Address` - Address of the identity reputation contract

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin

#### `set_escrow_contract`
Repoint the escrow contract this delivery contract cross-calls for every
escrow-backed operation (funding, refunds, releases, disputes). Added in Issue
#443 — previously the address was fixed at `init`, so any escrow upgrade forced
a redeployment of this contract and every delivery record with it.

**Parameters:**
- `admin: Address` - Admin address
- `escrow_contract: Address` - New escrow contract address

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin

#### `set_dispute_resolution_contract`
Configure the dispute-resolution contract that is the only caller permitted to
drive a delivery into `Disputed` (Issue #444).

**Parameters:**
- `admin: Address` - Admin address
- `dispute_contract: Address` - Address of the dispute resolution contract

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin

#### `get_dispute_resolution_contract`
Returns the configured dispute-resolution contract address, or `None` when unset.

#### `set_dispute_reputation_penalty`
Set the flat driver reputation penalty applied when a dispute resolves in the sender's favour.

**Parameters:**
- `caller: Address` - Admin address
- `penalty: u32` - New penalty value (must be at most `MAX_DISPUTE_REPUTATION_PENALTY`)

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `InvalidState` - New penalty exceeds the configured maximum

#### `set_dispute_reputation_reward`
Set the flat driver reputation credit awarded when a dispute resolves in the driver's favour (`resolve_dispute_pay_driver`).

**Parameters:**
- `caller: Address` - Admin address
- `reward: u32` - New reward value (must be at most `MAX_DISPUTE_REPUTATION_PENALTY`)

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `InvalidState` - New reward exceeds the configured maximum

**Events:** `dispute_reward_updated` - `(caller, old_reward, reward)`

#### `set_dispute_split_penalty`
Set the flat driver reputation penalty applied when a dispute is split (`resolve_dispute_split_funds`).

**Parameters:**
- `caller: Address` - Admin address
- `penalty: u32` - New penalty value (must be at most `MAX_DISPUTE_REPUTATION_PENALTY`)

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `InvalidState` - New penalty exceeds the configured maximum

**Events:** `dispute_split_penalty_updated` - `(caller, old_penalty, penalty)`

#### `set_dispute_resolution_limit`
Set the dispute auto-resolution window.

**Parameters:**
- `caller: Address` - Admin address
- `new_limit: u64` - New dispute-resolution limit in seconds

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `InvalidState` - `new_limit` is outside 86400 to 31536000 seconds (1 day to 365 days)

#### `update_dispute_time_limit`
Update the post-delivery dispute window.

**Parameters:**
- `caller: Address` - Admin address
- `new_limit: u64` - New time limit in seconds

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `InvalidState` - `new_limit` is outside 86400 to 31536000 seconds (1 day to 365 days)

### Query Functions

#### `is_admin`
Check whether an address holds admin privileges.

**Parameters:**
- `admin: Address` - Address to query

**Returns:** `bool`

#### `get_delivery_contract`
Return the configured delivery contract address.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Contract has not been initialized

#### `get_escrow_contract`
Return the configured escrow contract address.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Contract has not been initialized

#### `get_identity_reputation_contract`
Return the configured identity/reputation contract address.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Identity contract address not set

#### `get_dispute_time_limit`
Return the dispute time limit in seconds.

**Returns:** `u64`

#### `list_admins`
List the current dispute-resolution admins.

**Returns:** `Vec<Address>`

#### `get_dispute_reputation_penalty`
Return the configured dispute reputation penalty. If unset, the contract falls back to the default of 10 points.

**Returns:** `u32`

#### `get_dispute_reputation_reward`
Return the configured driver reward for a pay-driver dispute ruling. If unset, the contract falls back to the default of 5 points.

**Returns:** `u32`

#### `get_dispute_split_penalty`
Return the configured driver penalty for a split dispute ruling. If unset, the contract falls back to the default of 5 points.

**Returns:** `u32`

#### `get_dispute_resolution_limit`
Return the forced-resolution timeout used by `force_resolve_dispute`.

**Returns:** `u64`

#### `get_dispute`
Retrieve a full dispute record by delivery ID.

**Parameters:**
- `delivery_id: DeliveryId` - Delivery identifier

**Returns:** `DisputeCase`

**Errors:**
- `DeliveryNotFound` - No dispute exists for this delivery

#### `has_dispute`
Check whether a dispute record exists for a delivery without panicking (Issue #312).

**Parameters:**
- `delivery_id: DeliveryId` - Delivery identifier

**Returns:** `bool` — `true` if a record exists, `false` otherwise

**Authorization:** None required

**Notes:**
- Never panics for an unknown ID — use this to guard calls to `get_dispute`.
- `get_dispute` behavior is unchanged: it still panics with `DeliveryNotFound`
  for missing records.

#### `get_disputes_page`
Enumerate all disputes by page offset (Issue #313).  Returns delivery IDs in
raise-time order; resolve each to a full record via `get_dispute`.  Callers can
filter on `DisputeCase.status` to separate `Open` from resolved disputes.

**Parameters:**
- `offset: u32` - Zero-based start position in the enumeration index
- `limit: u32` - Maximum IDs to return (capped at 100 per call)

**Returns:** `Vec<DeliveryId>`

**Authorization:** None required

**Notes:**
- The index is append-only and never reordered; pages are stable across calls.
- Status filtering is the caller's responsibility.  Load each `DisputeCase` via
  `get_dispute` and inspect `status` to find `Open` entries.

#### `get_dispute_count`
Return the total number of disputes ever recorded (monotonically increasing).
Use with `get_disputes_page` to page through the full index without sentinel
calls (Issue #313).

**Parameters:** None

**Returns:** `u32`

**Authorization:** None required

### Dispute Lifecycle

#### `raise_dispute`
Open a dispute for an active, in-transit, or recently delivered delivery.

**Parameters:**
- `caller: Address` - Sender or recipient of the delivery
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Delivery sender or recipient

**Errors:**
- `Unauthorized` - Caller is neither sender nor recipient
- `InvalidState` - Delivery is in a non-disputable state, or the post-delivery dispute window has closed
- `DuplicateDelivery` - A dispute already exists for this delivery

**Events:** `dispute_raised`

**State Changes:**
- Creates a `DisputeCase` record with `DisputeStatus::Open`
- Calls `delivery_contract.raise_dispute` to transition delivery to `Disputed`
- Calls `escrow_contract.freeze_funds` to pause the escrow

#### `add_evidence_hash`
Attach a SHA-256 evidence hash to an open dispute.

**Parameters:**
- `caller: Address` - Sender, recipient, or driver submitting evidence
- `delivery_id: DeliveryId` - Delivery identifier
- `evidence_hash: BytesN<32>` - SHA-256 hash of the evidence document/image

**Authorization:** Delivery sender, recipient, or driver

**Errors:**
- `DeliveryNotFound` - No dispute exists for this delivery
- `InvalidState` - Dispute is not in `Open` status, or the calling party has already submitted this exact hash
- `Unauthorized` - Caller is not a party to the delivery
- `LimitExceeded` - The calling party has reached its per-party quota of 20 evidence hashes for this dispute

**Events:** `evidence_added`

**State Changes:**
- Appends `EvidenceEntry { submitter: caller, hash: evidence_hash }` to `DisputeCase.evidence_hashes`. The 20-hash cap is enforced **per submitting party**, so one party can neither exhaust another's quota nor lock the counterparty out.

#### `resolve_dispute_refund_sender`
Admin verdict: full refund to sender. Applies a reputation penalty to the driver.

**Parameters:**
- `caller: Address` - Admin address
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Admin only

Escrows of at least 1,000,000 raw token units require two distinct admins to
approve the same verdict. The first call records the proposed verdict without
moving funds; a different admin must call the same resolution entry point with
the same verdict to execute it. Lower-value escrow verdicts continue to execute
on the first call.

**Errors:**
- `Unauthorized` - Caller is not an admin
- `DeliveryNotFound` - No dispute exists for this delivery
- `InvalidState` - Dispute is not in `Open` status
- `ProviderNotFound` - No driver assigned to the delivery

**Events:** `dispute_resolved_refund`

**State Changes:**
- Sets `DisputeCase.status` to `ResolvedRefund`
- Calls `identity_reputation_contract.decrease_reputation` (−10 points, if configured)
- Calls `escrow_contract.resolve_dispute` with `release_to_driver = false`

**Example:**
```rust
dispute_contract.resolve_dispute_refund_sender(&admin, &delivery_id);
```

#### `resolve_dispute_pay_driver`
Admin verdict: full payout to driver.

**Parameters:**
- `caller: Address` - Admin address
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `DeliveryNotFound` - No dispute exists for this delivery
- `InvalidState` - Dispute is not in `Open` status

**Events:** `dispute_resolved_payout`

**State Changes:**
- Sets `DisputeCase.status` to `ResolvedPayout`
- Calls `escrow_contract.resolve_dispute` with `release_to_driver = true`
- Calls `identity_reputation_contract.award_reputation` with the configured `get_dispute_reputation_reward()` (default 5 points, if configured)

**Example:**
```rust
dispute_contract.resolve_dispute_pay_driver(&admin, &delivery_id);
```

#### `resolve_dispute_split_funds`
Admin verdict: split escrow funds between sender and driver.

**Parameters:**
- `caller: Address` - Admin address
- `delivery_id: DeliveryId` - Delivery identifier
- `sender_share_bps: u32` - Sender's share of the escrow in basis points (0–10 000)

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not an admin
- `DeliveryNotFound` - No dispute exists for this delivery
- `InvalidState` - Dispute is not in `Open` status

**Events:** `dispute_resolved_split`

**State Changes:**
- Sets `DisputeCase.status` to `Split`
- Calls `escrow_contract.resolve_dispute_split` with the specified basis-point split
- Calls `identity_reputation_contract.decrease_reputation` with the configured `get_dispute_split_penalty()` (default 5 points, if configured)

**Example:**
```rust
dispute_contract.resolve_dispute_split_funds(
    &admin,
    &delivery_id,
    5000  // 50/50 split
);
```

#### `force_resolve_dispute`
Allow any party to the delivery to force a default 50/50 split once the configured resolution window has elapsed.

**Parameters:**
- `caller: Address` - Sender, recipient, or assigned driver
- `delivery_id: DeliveryId` - Delivery identifier

**Authorization:** Any delivery party; the caller must be the sender, recipient, or the assigned driver.

**Errors:**
- `DeliveryNotFound` - No dispute exists for this delivery
- `Unauthorized` - Caller is not a party to the delivery
- `InvalidState` - Dispute is not `Open`, or the resolution limit has not yet elapsed

**Events:** `dispute_force_resolved`

**State Changes:**
- Marks the dispute as `Split`
- Records the forced resolution timestamp and resolver
- Calls `escrow_contract.resolve_dispute_split` with a 50/50 default sender/driver split

**Example:**
```rust
dispute_contract.force_resolve_dispute(&sender, &delivery_id);
```

---

## Fleet Management Contract

Manages fleets of drivers — fleet registration, treasury configuration, driver
invitations, and payout routing.

### Types

#### `FleetId`
```rust
pub type FleetId = u64;
```

#### `DriverFleetStatus`
```rust
pub enum DriverFleetStatus {
    Pending,  // Driver invited but has not yet accepted
    Active,   // Driver accepted and is an active fleet member
    Removed,  // Driver was removed from the fleet history
}
```

#### `FleetProfile`
```rust
pub struct FleetProfile {
    pub fleet_id:             FleetId,
    pub owner:                Address,
    pub treasury:             Address,
    pub active:               bool,
    pub total_active_drivers: u32,
    pub signers:              Vec<Address>,
    pub signature_threshold:  u32,
}
```

### Initialization

#### `init`
Initialize the fleet management contract.

**Parameters:**
- `admin: Address` - Contract administrator

**Authorization:** Contract deployer

**Errors:**
- `AlreadyInitialized` - Contract has already been initialized

**State Changes:**
- Sets the protocol admin
- Resets the fleet counter to `0`

#### `set_identity_contract`
Propose the identity/reputation contract used for automatic driver profile
creation on fleet registration. The active address remains unchanged until the
three-day review period elapses and `confirm_identity_contract` is called.

**Parameters:**
- `admin: Address` - Admin address
- `identity_contract: Address` - Address of the identity reputation contract

**Authorization:** Admin only

**Errors:**
- `NotInitialized` - Contract has not been initialized
- `Unauthorized` - Caller is not the stored admin

**Pending value:** `get_pending_identity_contract`

#### `confirm_identity_contract`
Apply the pending identity contract after its three-day review period.

**Parameters:** none

**Authorization:** Permissionless after the proposal's activation time

**Errors:** `NoPendingContractChange`, `ContractChangeTimelockNotElapsed`

#### `set_escrow_contract`
Propose the escrow contract used for fleet pause checks. It becomes active
after three days and a separate `confirm_escrow_contract` call. The pending
address is available through `get_pending_escrow_contract`.

#### `confirm_escrow_contract`
Apply the pending escrow contract after its three-day review period.

**Parameters:** none

**Authorization:** Permissionless after the proposal's activation time

**Errors:** `NoPendingContractChange`, `ContractChangeTimelockNotElapsed`

### Fleet Operations

#### `register_fleet`
Register a new fleet, returning its assigned fleet ID.

**Parameters:**
- `owner: Address` - Fleet owner (must sign the transaction)
- `treasury: Address` - Wallet receiving driver payouts for this fleet

**Authorization:** Owner (must sign)

**Returns:** `FleetId`

**Errors:**
- `NotInitialized` - Fleet counter not found (contract not initialized)

**Events:** `fleet_registered`

**State Changes:**
- Increments and persists the fleet counter
- Creates and stores a `FleetProfile`
- Calls `identity_reputation_contract.register_driver` for the owner when an identity contract is configured

#### `get_fleet`
Retrieve the stored profile for a fleet.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier

**Returns:** `FleetProfile`

**Errors:**
- `FleetNotFound` - No fleet with that ID exists

#### `has_fleet`
Check whether a fleet record exists without panicking (Issue #837).

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier

**Returns:** `bool` — `true` if a fleet with that ID exists (whether active or
deactivated), `false` for an unknown ID

**Authorization:** None required — read-only, no state mutation

**Notes:**
- Never panics for an unknown ID — use this to guard calls to `get_fleet`.
- `get_fleet_roster` returns an empty vector for both an unknown fleet and an
  existing fleet with no active drivers. Combine `has_fleet` with
  `get_fleet_roster` (or `get_fleet_roster_generation`) to distinguish the two.
- `get_fleet` behavior is unchanged: it still panics with `FleetNotFound` for
  missing records.
======

#### `deactivate_fleet`
Deactivate an active fleet. This is a terminal lifecycle step: new invitations are rejected and `get_payout_address` falls back to the driver's own address until a fleet is reactivated or replaced.

**Parameters:**
- `caller: Address` - Fleet owner or protocol admin
- `fleet_id: FleetId` - Fleet identifier

**Authorization:** Fleet owner or contract admin

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is neither the fleet owner nor the admin

**Events:** `fleet_deactivated`

#### `reactivate_fleet`
Reactivate a fleet previously stopped with `deactivate_fleet`, restoring normal
driver invitations and treasury-routed payouts. Mirrors the
`suspend_driver` / `reinstate_driver` lifecycle used by the
identity_reputation_contract.

**Parameters:**
- `caller: Address` - Fleet owner or protocol admin
- `fleet_id: FleetId` - Fleet identifier

**Authorization:** Fleet owner or contract admin

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is neither the fleet owner nor the admin
- `InvalidConfiguration` - The fleet is already active

**Events:** `fleet_reactivated`

**Notes:**
- The driver roster and `total_active_drivers` count are preserved across
  deactivation; reactivating does not restore removed drivers.
- Payout destinations for escrows created while the fleet was deactivated are
  unaffected — those were fixed at escrow creation time.

#### `admin_reassign_fleet_owner`
Propose an emergency reassignment for a compromised fleet-owner key. The reassignment does not take effect until the proposed address separately accepts it.

**Parameters:**
- `admin: Address` - Contract admin
- `fleet_id: FleetId` - Fleet identifier
- `new_owner: Address` - Replacement fleet owner

**Authorization:** Protocol admin only

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is not the admin

**State Changes:**
- Stores the pending new owner without changing the fleet profile.
- Re-proposing replaces the pending target.

**Events:** `fleet_owner_reassignment_proposed`

#### `accept_fleet_owner_reassignment`
Accept a pending admin-proposed owner reassignment. Only the exact proposed address may accept, and it must authorize the call.

**Parameters:**
- `new_owner: Address` - Proposed new owner (must sign)
- `fleet_id: FleetId` - Fleet identifier

**State Changes:**
- Updates `profile.owner` to `new_owner`
- Resets `profile.signers` to `[new_owner]` with `signature_threshold = 1`
- Clears any pending treasury update from the prior owner
- Removes the pending reassignment

**Events:** `fleet_owner_reassigned`

#### `admin_force_update_treasury`
Emergency override that replaces the fleet treasury without waiting for the owner's timelock. This bypasses the normal owner-initiated treasury-change flow and clears any pending owner-side update so it cannot overwrite the emergency address later.

**Scope — existing vs. future escrows (important):**
- **Future escrows:** any escrow created *after* this call snapshots the new
  treasury into its `EscrowPayoutAddress` at creation time, so its driver
  payout is routed to the emergency treasury.
- **Existing escrows:** escrows that already exist keep the
  `EscrowPayoutAddress` recorded when they were created. `payout_driver`
  honours that snapshot and does **not** re-read the fleet treasury, so this
  call does **not** redirect payouts for already-funded escrows. It is not an
  immediate redirect of in-flight payouts.

**Identifying existing snapshotted payouts:** read each escrow record and
inspect its stored `EscrowPayoutAddress` (the destination captured at creation)
rather than the fleet profile's current `treasury`. Escrows whose snapshot
still points at the old treasury will continue paying the old treasury until
they settle; only escrows created after the emergency update carry the new
address.

```rust
// Existing escrows keep their creation-time snapshot:
let escrow = escrow_contract.get_escrow(&delivery_id);
// escrow.payout_address is the destination payout_driver will honour,
// even if fleet_management_contract.get_fleet(&fleet_id).treasury changed.
```

**Parameters:**
- `admin: Address` - Contract admin
- `fleet_id: FleetId` - Fleet identifier
- `new_treasury: Address` - Replacement treasury address

**Authorization:** Protocol admin only

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is not the admin

**Events:** `fleet_treasury_force_updated`

#### `update_fleet_treasury`
Propose a new treasury wallet for an existing fleet. This does not take effect immediately; the change becomes eligible only after `TREASURY_CHANGE_TIMELOCK_SECONDS` (3 days) have elapsed.

**Parameters:**
- `owner: Address` - Fleet owner (must sign)
- `fleet_id: FleetId` - Fleet identifier
- `treasury: Address` - Proposed new treasury wallet address

**Authorization:** Fleet owner

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is not the fleet owner

**Events:** `fleet_treasury_change_proposed`

#### `confirm_fleet_treasury_update`
Apply a previously proposed treasury change once its timelock has elapsed.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier

**Errors:**
- `NoPendingTreasuryChange` - No treasury change has been proposed for this fleet
- `TimelockNotElapsed` - The proposal's timelock has not yet elapsed
- `FleetNotFound` - No fleet with that ID exists
- `FleetInactive` - The fleet has been deactivated since the change was
  proposed; a deactivated fleet's core configuration stays frozen (Issue #467)

**Events:** `fleet_treasury_updated`

#### `get_pending_treasury_update`
Return the pending treasury change for a fleet, if any.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier

**Returns:** `Option<PendingTreasuryChange>`

### Driver Management

#### `add_driver_to_fleet`
Invite a driver to join a fleet.

**Parameters:**
- `caller: Address` - Authorized signer or owner
- `fleet_id: FleetId` - Fleet identifier
- `driver: Address` - Driver to invite

**Authorization:** A signer authorized under the fleet's configured signer rule

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `FleetInactive` - The fleet has been deactivated
- `Unauthorized` - Caller is not an authorized signer
- `DriverAlreadyInvited` - A pending invite already exists for this driver
- `DriverAlreadyActive` - Driver is already an active member

**Events:** `driver_invited`

**State Changes:**
- Stores `DriverFleetStatus::Pending` for `(fleet_id, driver)`

#### `cancel_invite`
Cancel a driver's pending invite before it has been accepted.

**Parameters:**
- `owner: Address` - Authorized fleet signer
- `fleet_id: FleetId` - Fleet identifier
- `driver: Address` - Driver whose invite is being withdrawn

**Authorization:** An authorized signer for the fleet

**Behavior:** Transitions the invite record to the terminal `Removed` state (the record is preserved, not deleted) and extends its TTL, consistent with `remove_driver_from_fleet`. A previously cancelled driver can be re-invited.

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `InviteNotFound` - No pending invite exists for this driver
- `DriverAlreadyActive` - The driver is already active in the fleet

#### `accept_fleet_invite`
Accept a pending fleet invite.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier
- `driver: Address` - Driver accepting the invite (must sign)

**Authorization:** Driver (must sign)

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `FleetInactive` - The fleet has been deactivated since the invite was issued
- `InviteNotFound` - No pending invite exists for this driver
- `DriverAlreadyActive` - Driver is already an active member
- `RosterFull` - The fleet already holds `MAX_ROSTER_SIZE` active drivers
- `DriverNotRegistered` - The accepting address has no `DriverProfile` in the
  configured identity/reputation contract, so it could never legally complete a
  delivery (Issue #451). **The check is skipped entirely when no identity
  contract is configured.**

**Events:** `invite_accepted`

**State Changes:**
- Sets `DriverFleetStatus::Active` for `(fleet_id, driver)`
- Increments `FleetProfile.total_active_drivers`
- Appends the driver as an indexed roster entry

#### `remove_driver_from_fleet`
Remove a driver from a fleet. Either a signer on the fleet or the driver themselves may initiate the removal.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier
- `caller: Address` - Fleet signer or driver being removed (must sign)
- `driver: Address` - Driver to remove

**Authorization:** Fleet signer or the driver themselves

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is neither an authorized signer nor the driver
- `InviteNotFound` - No fleet record exists for this driver

**Events:** `driver_removed`

**State Changes:**
- Sets the driver's membership status to `Removed`
- Decrements `FleetProfile.total_active_drivers` if the driver was active
- Compacts the roster index so it remains contiguous

#### `get_driver_fleet_status`
Return the fleet membership status of a driver, or `None` if no record exists.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier
- `driver: Address` - Driver address

**Returns:** `Option<DriverFleetStatus>`

#### `get_fleet_roster`
Return a page of the active roster of drivers for a fleet.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier
- `offset: u32` - Roster index to start reading from
- `limit: u32` - Maximum entries to return, clamped to `MAX_ROSTER_PAGE_SIZE` (100)

**Returns:** `Vec<Address>` — the requested page, clamped to the fleet's actual active driver count

**Notes:** The roster is stored as individually keyed entries, so unbounded enumeration would exceed Soroban's ledger read-entry limits for large fleets (Issue #442). Iterate `offset` in `limit`-sized steps to page through the full roster.

**Consistency across pages (Issue #836):** Removing a driver swaps the last
roster member into the vacated slot, so the roster order can change between
page reads. Read `get_fleet_roster_generation(fleet_id)` before the first page
and again after each page; if the generation changed, the pages describe
different snapshots and enumeration must be restarted from `offset = 0`.

#### `get_fleet_roster_generation`
Return the current roster generation for a fleet (Issue #836).

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier

**Returns:** `u64` — a monotonically increasing counter that is incremented on
every membership change (invite accepted, driver removed, invite cancelled)

**Authorization:** None required — read-only, no state mutation

**Notes:**
- Use this to detect membership changes between paginated `get_fleet_roster`
  calls. If the generation differs from the value observed when enumeration
  started, discard the collected pages and restart from `offset = 0`.
- Returns `0` for a fleet that has never had a membership change, and for an
  unknown fleet ID (use `has_fleet` to distinguish the two).

#### `configure_signers`
Configure the signer set and signature threshold for a fleet.

**Parameters:**
- `owner: Address` - Fleet owner
- `fleet_id: FleetId` - Fleet identifier
- `signers: Vec<Address>` - Authorized signer addresses
- `threshold: u32` - Minimum signatures required to perform signer-gated actions

**Authorization:** Fleet owner only

**Errors:**
- `FleetNotFound` - No fleet with that ID exists
- `Unauthorized` - Caller is not the fleet owner
- `InvalidConfiguration` - Threshold is zero or exceeds the signer set size, or the signer set exceeds `MAX_SIGNERS_PER_FLEET` (20)

**Events:** `signers_configured`

#### `get_fleet_signers`
Return the configured signers and threshold for a fleet.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier

**Returns:** `(Vec<Address>, u32)`

### Payout Routing

#### `get_payout_address`
Return the address the escrow contract should route funds to for a given driver and fleet.

**Parameters:**
- `driver: Address` - Driver address
- `fleet_id: FleetId` - Fleet identifier

**Returns:** `Address` — the fleet treasury if the driver is an active member; otherwise the driver's own address

**Note on timing:** this value is consulted when an escrow is *created* and
stored as the escrow's `EscrowPayoutAddress` snapshot. `payout_driver` honours
that snapshot at settlement time, so later fleet treasury changes (including
`admin_force_update_treasury`) affect only escrows created afterwards. See
[`admin_force_update_treasury`](#admin_force_update_treasury) for how to
identify existing snapshotted payouts.

---

## Identity Reputation Contract

Manages on-chain driver and user profiles, KYC status, and reputation scoring.

### Types

#### `UserProfile`
Defined once in `shared_types` and imported here (no local redeclaration).
```rust
pub struct UserProfile {
    pub address:       Address,
    pub registered_at: u64,
}
```

#### `DriverProfile`
Defined once in `shared_types` and imported here (no local redeclaration).
```rust
pub struct DriverProfile {
    pub address:               Address,
    pub deliveries_completed:  u32,
    pub reputation_score:      u32,   // 0–100
    pub registered_at:         u64,
    pub kyc_verified:          bool,
    pub status:                DriverStatus,
}
```

#### `DriverStatus`
```rust
pub enum DriverStatus {
    Active,     // Registered and eligible to participate
    Suspended,  // Administratively suspended; profile preserved for audit
}
```

#### `DriverTier`
```rust
pub enum DriverTier {
    Bronze,  // score < 50
    Silver,  // 50 ≤ score < 75
    Gold,    // score ≥ 75
}
```

### Initialization

#### `init`
Initialize the contract with only an admin address.

**Parameters:**
- `admin: Address` - Contract administrator

**Authorization:** Contract deployer

**Errors:**
- `AlreadyInitialized` - Contract has already been initialized

#### `initialize`
Initialize the contract with an admin and peer contract addresses (delivery & dispute).

**Parameters:**
- `admin: Address` - Contract administrator (must sign)
- `delivery_contract: Address` - Address of the delivery contract
- `dispute_contract: Address` - Address of the dispute resolution contract

**Authorization:** Admin (must sign)

**Errors:**
- `AlreadyInitialized` - Contract has already been initialized

### Admin Operations

#### `get_admin`
Return the current admin address.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Contract has not been initialized

#### `set_reputation_config`
Set the scoring config for delivery completion-based reputation awards.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `config: ReputationConfig` - New reward configuration

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not the stored admin

**Events:** `reputation_config_updated` - `(admin, config)`

**Defaults:**
- `base_points = 5`
- `heavy_cargo_points = 3`
- `fragile_points = 2`

#### `get_reputation_config`
Return the configured reputation reward structure.

**Returns:** `ReputationConfig`

#### `set_delivery_contract`
Propose the delivery contract address allowed to call reputation updates. The
active address changes only after three days and a separate
`confirm_delivery_contract` call.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `delivery_contract: Address` - Address of the delivery contract

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not the stored admin

**Events:** `delivery_contract_change_proposed`; confirmation emits
`delivery_contract_updated` - `(admin, delivery_contract)`

#### `confirm_delivery_contract`
Apply the pending delivery contract after its three-day review period.

**Parameters:** none

**Authorization:** Permissionless after the proposal's activation time

#### `set_dispute_contract`
Set the address of the dispute-resolution contract that may authorize reputation changes.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `dispute_contract: Address` - Address of the dispute-resolution contract

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not the stored admin

**Events:** `dispute_contract_updated` - `(admin, dispute_contract)`

#### `get_delivery_contract`
Return the configured delivery contract address.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Contract has not been initialized

#### `get_dispute_contract`
Return the configured dispute contract address.

**Returns:** `Address`

**Errors:**
- `NotInitialized` - Contract has not been initialized

#### `set_authorized_contract`
Grant or revoke cross-contract call authorization.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `contract_addr: Address` - Contract to authorize or deauthorize
- `authorized: bool` - `true` to grant, `false` to revoke

**Authorization:** Admin only

**Errors:**
- `Unauthorized` - Caller is not the stored admin

**Events:** `authorized_contract_updated` - `(admin, contract_addr, authorized)`

#### `is_authorized_contract`
Check whether a contract address is authorized to make cross-contract calls.

**Parameters:**
- `contract_addr: Address` - Contract address to check

**Returns:** `bool`

#### `update_driver_kyc_status`
Update a driver's KYC verification status.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `driver: Address` - Driver whose KYC status is being updated
- `kyc_verified: bool` - New KYC verification status

**Authorization:** Admin only

**Errors:**
- `NotInitialized` - Contract has not been initialized
- `Unauthorized` - Caller is not the stored admin
- `ProviderNotFound` - Driver profile does not exist

**Events:** `kyc_status_updated`

**Example:**
```rust
identity_contract.update_driver_kyc_status(&admin, &driver, &true);
```

#### `suspend_driver`
Suspend a registered driver. Sets `DriverProfile.status` to `DriverStatus::Suspended`.

The profile record is **never deleted** — all history (reputation score,
deliveries completed, KYC status) is preserved. This prevents a suspended
driver from calling `register_driver` again to obtain a clean slate, since
that function is idempotent and returns the existing profile unchanged.

> **Note:** Gating `assign_driver` on driver suspension status is a deliberate
> follow-up task in `delivery_contract` and is out of scope here.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `driver: Address` - Driver to suspend

**Authorization:** Admin only

**Errors:**
- `NotInitialized` - Contract has not been initialized
- `Unauthorized` - Caller is not the stored admin
- `ProviderNotFound` - Driver profile does not exist
- `InvalidState` - Driver is already suspended

**Events:** `driver_suspended`

**State Changes:**
- Sets `DriverProfile.status` to `DriverStatus::Suspended`
- All other profile fields remain unchanged

**Example:**
```rust
identity_contract.suspend_driver(&admin, &driver);
```

#### `reinstate_driver`
Reinstate a previously suspended driver. Sets `DriverProfile.status` back to
`DriverStatus::Active`. All accumulated reputation and delivery history is retained.

**Parameters:**
- `admin: Address` - Admin address (must sign)
- `driver: Address` - Driver to reinstate

**Authorization:** Admin only

**Errors:**
- `NotInitialized` - Contract has not been initialized
- `Unauthorized` - Caller is not the stored admin
- `ProviderNotFound` - Driver profile does not exist
- `InvalidState` - Driver is already active (not suspended)

**Events:** `driver_reinstated`

**State Changes:**
- Sets `DriverProfile.status` to `DriverStatus::Active`

**Example:**
```rust
identity_contract.reinstate_driver(&admin, &driver);
```

#### `is_driver_suspended`
Check whether a driver's profile is currently suspended.

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `bool` — `true` if the profile exists and has `DriverStatus::Suspended`, `false` otherwise

**Example:**
```rust
let suspended: bool = identity_contract.is_driver_suspended(&driver);
```

### Profile Management

#### `register_driver`
Register a new driver profile with a starting reputation score of 50.
Idempotent: if a profile already exists for this address, the existing
profile is returned unchanged (no event, no state mutation), mirroring
`register_user`. This means a suspended driver cannot reset their score by
re-registering, and cross-contract callers do not need defensive
pre-checks to avoid an `AlreadyInitialized` panic.

**Parameters:**
- `driver: Address` - Driver address (must sign)

**Authorization:** Driver (must sign)

**Returns:** `DriverProfile` — the newly created profile, or the existing one

**Events:** `driver_registered` (first registration only)

**State Changes:**
- Creates `DriverProfile` with `reputation_score = 50`, `deliveries_completed = 0`, `kyc_verified = false`

**Example:**
```rust
identity_contract.register_driver(&driver);
```

#### `register_user`
Register a new user (sender/recipient) profile. Idempotent: if a profile
already exists for this address, the existing profile is returned unchanged.

**Parameters:**
- `user: Address` - User address (must sign)

**Authorization:** User (must sign)

**Returns:** `UserProfile` — the newly created profile, or the existing one

**Events:** `user_registered` (first registration only)

#### `get_driver_profile`
Retrieve a driver's profile.

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `DriverProfile`

**Errors:**
- `ProviderNotFound` - Driver profile does not exist

#### `get_user_profile`
Retrieve a user's profile.

**Parameters:**
- `user: Address` - User address

**Returns:** `UserProfile`

**Errors:**
- `ProviderNotFound` - User profile does not exist

#### `has_user_profile`
Check whether a user profile exists.

**Parameters:**
- `user: Address` - User address

**Returns:** `bool`

#### `has_driver_profile`
Check whether a driver profile already exists.

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `bool`

### Reputation Management

#### `increase_reputation`
Increase a driver's reputation score after a successful delivery.

**Parameters:**
- `caller: Address` - Must be the delivery contract or dispute contract
- `driver: Address` - Driver whose score is being updated
- `delivery_id: u64` - Delivery identifier (for event emission)
- `weight_grams: u32` - Cargo weight in grams (>5 000 g adds bonus points)
- `fragile: bool` - Whether the cargo was fragile (adds bonus points)

**Authorization:** Delivery contract or dispute contract only

**Errors:**
- `NotInitialized` - Contract addresses not configured
- `Unauthorized` - Caller is not an authorized contract
- `ProviderNotFound` - Driver profile does not exist
- `InvalidState` - Driver is suspended (reputation is frozen until reinstatement)

**Events:** `reputation_increased`

**State Changes:**
- Adds base 5 points + 3 for heavy cargo (>5 000 g) + 2 for fragile cargo
- Caps `reputation_score` at 100
- Increments `deliveries_completed`
- Rejected with `InvalidState` while the driver is suspended

**Example:**
```rust
identity_contract.increase_reputation(
    &delivery_contract,
    &driver,
    1u64,      // delivery_id
    6000u32,   // weight_grams (adds bonus)
    true       // fragile (adds bonus)
);
```

#### `decrease_reputation`
Decrease a driver's reputation score following a dispute resolved in the sender's favour.

**Parameters:**
- `caller: Address` - Must be the delivery contract or dispute contract
- `driver: Address` - Driver whose score is being penalised
- `points: u32` - Number of reputation points to deduct

**Authorization:** Delivery contract or dispute contract only

**Errors:**
- `NotInitialized` - Contract addresses not configured
- `Unauthorized` - Caller is not an authorized contract
- `ProviderNotFound` - Driver profile does not exist

**Events:** `reputation_decreased`

**State Changes:**
- Decreases `reputation_score` by `points`, flooring at 0 (saturating subtraction)
- Deliberately **not** gated on driver suspension — penalties must still land
  while a driver is suspended (only reputation _increases_ freeze on suspension)

**Example:**
```rust
identity_contract.decrease_reputation(
    &dispute_contract,
    &driver,
    10u32  // deduct 10 points
);
```

#### `award_reputation`
Add a flat reputation credit to a driver — used when a dispute is resolved in the
driver's favour. Unlike `increase_reputation`, this does **not** derive points
from cargo attributes and does **not** increment `deliveries_completed` (a dispute
ruling is not a delivery completion, and counting it as one would double-count if
the delivery is later confirmed).

**Parameters:**
- `caller: Address` - Must be the delivery contract or dispute contract
- `driver: Address` - Driver whose score is being credited
- `points: u32` - Number of reputation points to add

**Authorization:** Delivery contract or dispute contract only

**Errors:**
- `Unauthorized` - Caller is not an authorized contract
- `ProviderNotFound` - Driver profile does not exist
- `InvalidState` - Driver is suspended (reputation is frozen until reinstatement)

**Events:** `reputation_awarded`

**State Changes:**
- Increases `reputation_score` by `points`, capped at 100
- Leaves `deliveries_completed` unchanged
- Rejected with `InvalidState` while the driver is suspended

**Example:**
```rust
identity_contract.award_reputation(
    &dispute_contract,
    &driver,
    5u32  // flat dispute reward
);
```

### Tier & Eligibility

#### `get_driver_tier`
Return the driver's current tier based on their reputation score.

| Score range | Tier   |
|-------------|--------|
| 0 – 49      | Bronze |
| 50 – 74     | Silver |
| 75 – 100    | Gold   |

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `DriverTier`

**Errors:**
- `ProviderNotFound` - Driver profile does not exist

#### `is_eligible_for_enterprise`
Check whether a driver's reputation score meets the enterprise threshold (≥ 75).

**Parameters:**
- `driver: Address` - Driver address

**Returns:** `bool`

**Errors:**
- `ProviderNotFound` - Driver profile does not exist

---

## Settlement Contract

Handles cross-border currency swaps during escrow release, allowing drivers to
receive payment in their preferred asset via an admin-configured swap router.
The configured router must implement `swap_exact_tokens_for_tokens` with
`(caller, from_token, to_token, recipient, amount, min_amount_out)` arguments
and return the actual `amount_out`. It must consume the approved source amount
and deliver output directly to `recipient`. The escrow funds the settlement
contract immediately before invoking the swap. Swaps must execute before the
provided deadline, which is capped at 300 seconds after the current ledger
timestamp.

### Initialization

#### `init`
Initialize the settlement contract.

**Parameters:**
- `admin: Address` - Contract administrator (must sign)

**Authorization:** Admin (must sign)

### Query Functions

#### `set_swap_router`
Configure the trusted swap router.

**Parameters:**
- `admin: Address` - Contract administrator (must sign)
- `router: Address` - Router implementing the swap interface described above

**Authorization:** Admin (must sign)

#### `get_swap_router`
Return the configured swap router, if one has been set.

**Returns:** `Option<Address>`

#### `get_driver_preference`
Return the driver's preferred asset for payment, if one has been set.

**Parameters:**
- `_driver: Address` - Driver address

**Returns:** `Option<Address>` — the preferred payout token, or `None` when no
preference is set

**Timing — preferences are read at settlement time, not at funding time:**
`payout_driver` queries `get_driver_preference` when the escrow is *settled*,
rather than snapshotting the preferred asset when the escrow is funded. A
preference change therefore affects **already-funded escrows** that have not yet
settled. This differs from the fleet treasury destination, which *is*
snapshotted into `EscrowPayoutAddress` at escrow creation and is unaffected by
later fleet changes.

**Funded-before-change example:**
1. A sender funds an escrow for driver D while D's preference is `None` (or
   `USDC`).
2. Before the escrow settles, D sets their preference to `EURC`.
3. When the escrow settles, `payout_driver` reads the *current* preference and
   pays out in `EURC` — the change applies to the escrow that was funded before
   the change.

**Default-token path:** when `get_driver_preference` returns `None`, the payout
uses the protocol's default token (the escrow's configured token) with no swap.
Clearing a preference (setting it back to `None`) therefore returns the driver
to the default-token path for all subsequent settlements, including escrows
funded while a preference was set.

**Interaction with fleet treasury routing:** asset selection and destination
routing are independent. The *destination* (fleet treasury vs. the driver's own
address) is fixed by the `EscrowPayoutAddress` snapshot taken at escrow
creation, while the *asset* is chosen at settlement time from the driver's
current preference. A preference change alters which token is paid but never
changes where it is sent; a fleet treasury change alters future destinations
but never changes the asset.

### Settlement Operations

#### `execute_settlement_swap`
Execute an asset swap and transfer the output to a recipient.

Intended to integrate with the Stellar DEX or a liquidity pool to convert
`from_token` to `to_token` before crediting `recipient` with at least
`min_amount_out`.

**Parameters:**
- `caller: Address` - Authorized caller (must sign)
- `from_token: Address` - Source token contract address
- `to_token: Address` - Target token contract address
- `recipient: Address` - Address receiving the swapped funds
- `amount: i128` - Amount of `from_token` to swap
- `min_amount_out: i128` - Minimum acceptable output (slippage guard)
- `deadline: u64` - Unix timestamp after which the swap must be rejected; must
  be no more than 300 seconds after the current ledger timestamp

**Authorization:** Caller (must sign)

**Errors:**
- `SwapRouterNotConfigured` - No router has been configured.
- `InvalidSwapParameters` - Amount, token pair, or minimum output is invalid.
- `InsufficientSwapBalance` - Settlement does not hold the requested input.
- `SwapOutputBelowMinimum` - Router output is below `min_amount_out`.
- `SwapInputNotConsumed` - Router did not consume the exact approved input.
- `InvalidSwapDeadline` - Deadline is expired or exceeds the 300-second window.

**Returns:** `()`

#### `get_driver_fleet_status`
Get driver's status in a fleet.

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier
- `driver: Address` - Driver address

**Returns:** `Option<DriverFleetStatus>` — Pending, Active, or None

### Enumeration

#### `get_fleet_roster`
Get a page of drivers in a fleet (both pending and active).

**Parameters:**
- `fleet_id: FleetId` - Fleet identifier
- `offset: u32` - Roster index to start reading from
- `limit: u32` - Maximum entries to return, clamped to `MAX_ROSTER_PAGE_SIZE` (100)

**Returns:** `Vec<Address>` — list of driver addresses for the requested page

**Notes:** Membership changes can reorder the roster between page reads. Read
`get_fleet_roster_generation(fleet_id)` before and after each page and restart
enumeration from `offset = 0` if the generation changed (Issue #836).

---

## Shared Types

### Enums

#### `DeliveryStatus`
```rust
pub enum DeliveryStatus {
    Pending,    // Created, awaiting driver
    Active,     // Driver assigned
    InTransit,  // Driver confirmed pickup
    Delivered,  // Recipient confirmed
    Disputed,   // Under dispute resolution
    Cancelled,  // Cancelled by sender
    Resolved,   // Dispute outcome applied to escrow
}
```

**Valid Transitions:**
- Pending → Active, Cancelled
- Active → InTransit, Disputed, Cancelled
- InTransit → Delivered, Disputed, Cancelled
- Delivered → Disputed
- Disputed → Delivered (via dispute resolution), Resolved (via refund, payout, or split)
- Cancelled, Resolved → (terminal states)

#### `EscrowState`
```rust
pub enum EscrowState {
    Locked,    // Funds secured, awaiting release/refund
    Released,  // Funds paid to driver
    Refunded,  // Funds returned to sender
    Paused,    // Frozen due to dispute
}
```

#### `CargoCategory`
```rust
pub enum CargoCategory {
    Documents,
    Electronics,
    Perishables,
    Clothing,
    General,
}
```

### Structs

#### `DeliveryRecord`
```rust
pub struct DeliveryRecord {
    pub delivery_id: DeliveryId,
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>,
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub delivered_at: Option<u64>,
    pub transit_started_at: Option<u64>,
}
```

#### `EscrowRecord`
```rust
pub struct EscrowRecord {
    pub sender: Address,
    pub recipient: Address,
    pub driver: Address,
    pub token: Address,
    pub amount: i128,
    pub status: EscrowState,
    pub created_at: u64,
    pub disputed_by: Option<Address>,
    pub disputed_at: Option<u64>,
}
```

`amount` is the escrowed value in raw token units (`i128`) and is unrelated to
[`get_sender_volume`](#get_sender_volume), which counts completed settlements
(`u32`). The payout destination recorded at creation (`EscrowPayoutAddress`) is
honoured by `payout_driver` at settlement time and is not rewritten by later
fleet treasury updates.

#### `DeliveryMetadata`
```rust
pub struct DeliveryMetadata {
    pub delivery_id: u64,
    pub origin: String,
    pub destination: String,
    pub cargo_description: CargoDescriptor,
    pub created_at: u64,
    pub estimated_delivery: u64,
}
```

### Delivery Metadata Visibility

`DeliveryMetadata` is written directly into persistent contract storage by
`create_delivery` and `create_deliveries_batch`. **Every field is publicly
readable from ledger state** — anyone can call `get_delivery` or inspect the
ledger, so none of these values may be treated as confidential application
fields.

| Field | Written on chain | Visibility |
|-------|------------------|------------|
| `delivery_id` | Yes | Public |
| `origin` | Yes | Public |
| `destination` | Yes | Public |
| `cargo_description` (`weight_grams`, `category`, `fragile`) | Yes | Public |
| `created_at` | Yes | Public |
| `estimated_delivery` | Yes | Public |

**Off-chain reference boundaries:** Store only non-sensitive references on
chain (for example, hashed or opaque location IDs) and keep detailed street
addresses, recipient contact details, and other personal data in your own
off-chain system. The on-chain `origin` and `destination` strings must still be
2–256 bytes, so an opaque reference such as `"loc:9f2c1a"` satisfies validation
without disclosing the real address.

**Example — non-sensitive references:**
```rust
use shared_types::{DeliveryMetadata, CargoDescriptor, CargoCategory};

// Detailed addresses live in the application's off-chain database, keyed by
// these opaque references. Only the references are written on chain.
let metadata = DeliveryMetadata {
    delivery_id: 1,
    origin: String::from_str(&env, "loc:9f2c1a"),      // opaque pickup reference
    destination: String::from_str(&env, "loc:4b7e02"), // opaque drop-off reference
    cargo_description: CargoDescriptor {
        weight_grams: 50000,
        category: CargoCategory::Electronics,
        fragile: true,
    },
    created_at: env.ledger().timestamp(),
    estimated_delivery: env.ledger().timestamp() + 86400 * 3,
};

let delivery_id = delivery_contract.create_delivery(&sender, &recipient, &metadata);
```

**Deletion does not erase history:** Deleting local application data or
off-chain records does not erase historical ledger data. Values written to
persistent contract storage remain readable from the ledger (and from any
event-replay index built from it) for as long as the ledger history is
retained. Treat anything placed in `DeliveryMetadata` as permanently public.

#### `CargoDescriptor`
```rust
pub struct CargoDescriptor {
    pub weight_grams: u32,
    pub category: CargoCategory,
    pub fragile: bool,
}
```

`CargoDescriptor::has_valid_weight()` accepts inclusive weights from 1 gram through
1,000,000 grams (1,000 kg); delivery metadata validation uses the same method.

#### `DriverProfile`
```rust
pub struct DriverProfile {
    pub address: Address,
    pub deliveries_completed: u32,
    pub reputation_score: u32,
    pub registered_at: u64,
    pub kyc_verified: bool,
    pub status: DriverStatus,       // Active or Suspended
}
```

### Errors

#### `FaniLabError`
```rust
pub enum FaniLabError {
    Unauthorized = 1,           // Not authorized for this operation
    AlreadyInitialized = 2,     // Contract already initialized
    NotInitialized = 3,         // Contract not initialized
    DeliveryNotFound = 4,       // Invalid delivery ID
    InvalidState = 5,           // Invalid state transition
    InsufficientFunds = 6,      // Balance too low
    DuplicateDelivery = 8,      // Delivery ID exists
    ProviderNotFound = 9,       // Driver not found
    ProtocolPaused = 11,        // Protocol paused, fund movements halted
    LimitExceeded = 12,         // A bounded collection is already at its max length
    TimelockNotElapsed = 13,    // A timelocked operation was attempted too early
}
```

### Events

All events are defined in `shared_types::events`:

- `delivery_created` - New delivery created
- `escrow_funded` - Funds locked in escrow
- `driver_assigned` - Driver assigned to delivery
- `delivery_confirmed` - Recipient confirmed delivery
- `escrow_released` - Funds released to driver
- `delivery_disputed` - Dispute raised
- `escrow_refunded` - Funds returned to sender
- `dispute_resolved` - Dispute resolved by admin

---

## Error Handling

All contract functions that can fail return Soroban errors via `panic_with_error!` macro.

**Error Handling Best Practices:**
1. Check return status codes
2. Parse error discriminant from `Status` object
3. Match against error enum values
4. Implement retry logic for network failures
5. Log all errors for debugging

### Error Codes by Contract

A raw Soroban error (`Error(Contract, #N)`) only carries a numeric code — the meaning of that
code depends on which contract raised it. Each contract defines its own `#[contracterror]`
enum starting from `1`, so the same number means different things in different contracts.

The full, canonical table of every error variant in the workspace — labeled by originating
contract, so an integrator handling errors from a multi-contract call chain can look up any
`(contract, code)` pair in one place — lives in **[`docs/ERROR_CODES.md`](./ERROR_CODES.md)**.
That file is the single source of truth; update it (not this section) when error variants
change.

---

## Rate Limits & Constraints

### Soroban Limits
- Max contract size: 64 KB (WASM)
- Max CPU instructions per invocation: configurable
- Max memory: 40 MB
- Max storage entry size: 64 KB
- Max ledger entries per invocation: 256

### FaniLab Constraints
- Platform fee: 0% - 10% (10,000 basis points)
- Delivery ID: u64 (18 quintillion max)
- String fields: Limited by storage entry size
- TTL: 518,400 ledgers (~30 days default)

---

## SDKs and Client Libraries

### JavaScript/TypeScript
```typescript
import { Contract, networks } from '@stellar/stellar-sdk';

const escrow = new Contract(escrowContractId);
await escrow.call('release_escrow', recipient, deliveryId);
```

### Rust
```rust
use escrow_contract::EscrowContractClient;

let client = EscrowContractClient::new(&env, &contract_id);
client.release_escrow(&recipient, &delivery_id);
```

---

**API Version**: 1.0.0  
**Last Updated**: January 2026  
**Soroban SDK**: 27.0.0
