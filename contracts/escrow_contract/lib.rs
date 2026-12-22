#![no_std]

use shared_types::{
    escrow_key, events, is_admin, ttl, DeliveryRecord, DeliveryStatus, EscrowRecord, EscrowStatus,
    FaniLabError, PendingPeerContractChange, ProtocolConfig, StorageKey,
};
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, token, Address, Env,
    IntoVal, Symbol,
};

pub mod constants {
    /// On-chain protocol version for the escrow contract's stored
    /// `ProtocolConfig` and `get_protocol_version()`.
    ///
    /// This is an **independent** identifier from the crate/package version
    /// declared in `contracts/*/Cargo.toml` and from the git release tag
    /// (`vX.Y.Z`). The crate version and release tag track the source and
    /// published-artifact history and must agree with each other (enforced by
    /// `.github/workflows/release.yml`). `PROTOCOL_VERSION` instead tracks the
    /// on-chain data/behaviour contract and only bumps when that changes in a
    /// way on-chain or off-chain consumers must branch on. A crate release
    /// with no protocol-observable change leaves this value untouched.
    pub const PROTOCOL_VERSION: u32 = 1;
    pub const MAX_BATCH_SIZE: u32 = 100;
    pub const DEFAULT_ESCROW_EXPIRY_SECONDS: u64 = 30 * 24 * 60 * 60; // 30 days
    pub const MAX_PLATFORM_FEE_BPS: u32 = 1000;
    pub const MAX_SLIPPAGE_TOLERANCE_BPS: u32 = 1000;
    pub const SETTLEMENT_CONTRACT_TIMELOCK_SECONDS: u64 = 3 * 24 * 60 * 60; // 3 days
    /// Default time a recipient has, after confirming delivery (i.e. after
    /// `mark_holdback_escrow` moves an escrow into `Holdback`), to either
    /// release it to the driver or raise a dispute before the driver may
    /// claim it permissionlessly via `release_expired_holdback`.
    /// Admin-configurable via `set_holdback_window`, subject to
    /// `MIN_HOLDBACK_WINDOW_SECONDS` (Issue #192).
    ///
    /// Issue #828: the window is snapshotted as a per-escrow deadline when the
    /// escrow enters `Holdback`; later changes to the setting apply only to
    /// escrows that enter `Holdback` afterwards.
    pub const DEFAULT_HOLDBACK_WINDOW_SECONDS: u64 = 3 * 24 * 60 * 60; // 3 days
    /// Minimum permitted holdback window. Mirrors the
    /// `MIN_DISPUTE_TIME_LIMIT` precedent in `dispute_resolution_contract`:
    /// it stops an admin from configuring a window so short it defeats the
    /// recipient's realistic opportunity to release or dispute the escrow
    /// before the driver can claim it unilaterally.
    pub const MIN_HOLDBACK_WINDOW_SECONDS: u64 = 24 * 60 * 60; // 1 day
    /// Maximum permitted holdback window to prevent accidental or malicious
    /// configuration from making release timelines impractically long.
    pub const MAX_HOLDBACK_WINDOW_SECONDS: u64 = 365 * 24 * 60 * 60; // 1 year
}

fn require_admin(env: &Env, caller: &Address) {
    let stored_admin: Address = env
        .storage()
        .instance()
        .get(&StorageKey::Admin)
        .unwrap_or_else(|| panic_with_error!(env, FaniLabError::NotInitialized));
    if *caller != stored_admin {
        panic_with_error!(env, FaniLabError::Unauthorized);
    }
}

fn require_dispute_resolution_caller(env: &Env, caller: &Address, amount: i128) {
    if let Some(dispute_contract) = env
        .storage()
        .instance()
        .get::<_, Address>(&DataKey::DisputeResolutionContract)
    {
        if *caller == dispute_contract {
            caller.require_auth();
            return;
        }
    }

    caller.require_auth();
    require_admin(env, caller);
    if amount >= HIGH_VALUE_DISPUTE_THRESHOLD {
        panic_with_error!(env, FaniLabError::Unauthorized);
    }
}

fn is_protocol_paused(env: &Env) -> bool {
    // Reads fail *open*: an absent entry is treated as "not paused". If the
    // instance entry were ever archived, a protocol paused during an incident
    // would silently become unpaused — which is why every writer of the
    // paused flag (and of anything else in instance storage) must call
    // `extend_instance_ttl` after writing. See Issue #299.
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

fn require_not_paused(env: &Env) {
    if is_protocol_paused(env) {
        panic_with_error!(env, FaniLabError::ProtocolPaused);
    }
}

fn load_protocol_config(env: &Env) -> ProtocolConfig {
    env.storage()
        .instance()
        .get(&StorageKey::ProtocolConfig)
        .unwrap_or_else(|| panic_with_error!(env, FaniLabError::NotInitialized))
}

fn save_protocol_config(env: &Env, config: &ProtocolConfig) {
    env.storage()
        .instance()
        .set(&StorageKey::ProtocolConfig, config);
}

/// Extend the TTL of the contract's instance-storage entry.
///
/// Instance storage holds the admin address, `ProtocolConfig`, the paused
/// flag, and every peer-contract address. Every function that writes to
/// instance storage must call this immediately afterwards so the entry
/// cannot be archived while the protocol is otherwise idle — the sharpest
/// edge being a protocol paused during an incident (when ordinary escrow
/// activity, which would otherwise keep the entry alive, has stopped).
///
/// Routing every call site through this one helper is the guard against a
/// future admin function silently omitting the extension: Issue #25 fixed
/// three writers and left three behind, and Issue #299 is that follow-up.
fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
}

/// Shared escrow state transition behind `freeze_funds` and
/// `admin_freeze_funds`: move a Locked/Holdback escrow into the Paused
/// (disputed) state. `actor` is the authorized caller recorded in the
/// `funds_frozen` event. Never transfers funds, so both entry points stay
/// usable while the protocol is paused (Issue #461).
#[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
fn apply_freeze_funds(env: &Env, actor: &Address, delivery_id: u64) {
    let mut record = load_escrow(env, delivery_id);
    // Issue #294: reject terminal states (Released, Refunded, Split) with a
    // typed error so the caller — typically dispute_resolution_contract::
    // raise_dispute — gets a transaction revert rather than a silent no-op.
    // This prevents an unresolvable DisputeCase from being recorded against
    // a delivery whose funds are already gone.
    //
    // Already-Paused is treated as a safe no-op: raise_dispute in the
    // delivery contract may call freeze_funds a second time in certain
    // re-entry paths (e.g. Delivered → Disputed after the escrow was already
    // paused by a direct escrow::raise_dispute call), and that double-call
    // must succeed harmlessly rather than reverting the whole dispute chain.
    // An already-Paused escrow has its funds secured — the goal of freeze —
    // so repeating the operation changes nothing meaningful and is documented
    // here as an intentional, stable contract.
    match record.status {
        EscrowStatus::Locked | EscrowStatus::Holdback => {
            record.status = EscrowStatus::Paused;
            record.disputed_by = Some(actor.clone());
            record.disputed_at = Some(env.ledger().timestamp());
            save_escrow(env, delivery_id, &record);
            // Issue #828: leaving `Holdback` invalidates the snapshotted
            // recovery deadline.
            env.storage()
                .persistent()
                .remove(&DataKey::HoldbackDeadline(delivery_id));
            env.events().publish(
                (Symbol::new(env, "funds_frozen"), delivery_id),
                (actor.clone(), env.ledger().timestamp()),
            );
        }
        EscrowStatus::Paused => {
            // Already frozen — safe no-op (see comment above).
        }
        // Released, Refunded, Split: funds are no longer held by this
        // contract; freezing them is meaningless and would leave the
        // dispute contract with an unresolvable DisputeCase. Panic so
        // the calling transaction reverts cleanly.
        _ => {
            panic_with_error!(env, FaniLabError::InvalidState);
        }
    }
}

fn calculate_fee(amount: i128, platform_fee_bps: u32) -> i128 {
    amount.saturating_mul(platform_fee_bps as i128) / 10_000
}

/// Validates a volume tier list before it is written to storage.
///
/// `get_effective_fee_bps` walks the stored tiers in reverse and returns on
/// the first entry whose `volume_threshold` the sender meets, which is only
/// correct if the list is sorted strictly ascending by `volume_threshold`.
/// This also rejects duplicate thresholds, since a strictly ascending
/// sequence cannot repeat a value. Each tier's `discount_bps` is bounded by
/// `MAX_PLATFORM_FEE_BPS` so a misconfigured tier can never be worse than a
/// silently-saturated 0% fee or an out-of-range value.
fn validate_volume_tiers(env: &Env, tiers: &soroban_sdk::Vec<VolumeTier>) {
    let mut prev_threshold: Option<u32> = None;
    for i in 0..tiers.len() {
        let tier = tiers.get(i).unwrap();
        if tier.discount_bps > constants::MAX_PLATFORM_FEE_BPS {
            panic_with_error!(env, EscrowError::InvalidFee);
        }
        if let Some(prev) = prev_threshold {
            if tier.volume_threshold <= prev {
                panic_with_error!(env, EscrowError::InvalidFee);
            }
        }
        prev_threshold = Some(tier.volume_threshold);
    }
}

fn validate_token_contract(env: &Env, token: &Address) {
    let result = env.try_invoke_contract::<u32, soroban_sdk::Error>(
        token,
        &Symbol::new(env, "decimals"),
        soroban_sdk::vec![env],
    );
    if !matches!(result, Ok(Ok(_))) {
        panic_with_error!(env, EscrowError::InvalidToken);
    }
}

/// Resolve the effective platform fee for a sender given their completed
/// settlement count.
///
/// `sender_volume` is the sender's `SenderVolume` counter — a `u32` count of
/// completed settlements, **not** a token amount or a value total. Each tier's
/// `volume_threshold` is compared against that count (`sender_volume >=
/// tier.volume_threshold`), so a threshold of `10` is reached by the sender's
/// 11th settlement (the first settlement evaluated with a count of 10).
fn get_effective_fee_bps(env: &Env, base_fee_bps: u32, sender_volume: u32) -> u32 {
    let tiers: Option<soroban_sdk::Vec<VolumeTier>> =
        env.storage().persistent().get(&DataKey::VolumeTiers);

    if let Some(tier_list) = tiers {
        for i in (0..tier_list.len()).rev() {
            if let Some(tier) = tier_list.get(i) {
                if sender_volume >= tier.volume_threshold {
                    return base_fee_bps.saturating_sub(tier.discount_bps);
                }
            }
        }
    }

    base_fee_bps
}

fn get_settlement_contract(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::SettlementContract)
}

/// Current holdback window (seconds). Used only when an escrow *enters*
/// `Holdback` (to snapshot its recovery deadline) and as the legacy fallback
/// for records that predate the stored deadline (Issue #828).
fn get_holdback_window(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::HoldbackWindow)
        .unwrap_or(constants::DEFAULT_HOLDBACK_WINDOW_SECONDS)
}

/// Return the configured delivery contract address, if any.
/// Used by `create_escrow` / `create_escrows_batch` to optionally verify that
/// a delivery record exists and matches the supplied parties (Issue #295).
fn get_delivery_contract(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::DeliveryContract)
}

/// When the delivery contract is configured, cross-call it to verify that:
/// 1. The delivery exists (panics with DeliveryNotFound if not).
/// 2. The supplied `recipient` matches the delivery record's recipient.
/// 3. The supplied `driver` matches the delivery record's driver, OR the
///    delivery has no driver yet (the driver field is `None`, meaning
///    `assign_driver` hasn't been called yet — the ordering constraint is
///    documented: escrow creation may precede or follow driver assignment, but
///    if a driver is already assigned its address must agree with the escrow).
///
/// When no delivery contract is configured the check is skipped entirely so
/// existing deployments and tests that don't wire up the delivery contract
/// continue to work unchanged — matching the optional integration pattern used
/// by the fleet-management and settlement integrations.
///
/// Cross-contract call cost note: this adds one `get_delivery` call to the hot
/// escrow-creation path. The integrity benefit — preventing orphaned escrows
/// and mismatched-party escrows that permanently consume a delivery_id — is
/// judged to outweigh the ~1 instruction overhead for deployments that enable
/// the check. Deployments that cannot afford the cost simply leave the delivery
/// contract unconfigured (Issue #295).
fn verify_delivery_if_configured(
    env: &Env,
    delivery_id: u64,
    recipient: &Address,
    driver: &Address,
) {
    let delivery_addr = match get_delivery_contract(env) {
        Some(addr) => addr,
        None => return,
    };

    let delivery: DeliveryRecord = env.invoke_contract(
        &delivery_addr,
        &Symbol::new(env, "get_delivery"),
        soroban_sdk::vec![env, shared_types::DeliveryId::from(delivery_id).into_val(env)],
    );

    if delivery.recipient != *recipient {
        panic_with_error!(env, EscrowError::InvalidParties);
    }

    // If a driver is already assigned, it must match. If unassigned (None),
    // the check is deferred — the driver may be assigned after escrow creation.
    if let Some(assigned_driver) = &delivery.driver {
        if *assigned_driver != *driver {
            panic_with_error!(env, EscrowError::InvalidDriver);
        }
    }
}

fn get_fleet_management_contract(env: &Env) -> Option<Address> {
    env.storage()
        .instance()
        .get(&DataKey::FleetManagementContract)
}

/// Authorize the delivery-lifecycle transitions `mark_holdback_escrow` and
/// `release_escrow` (Issue #466).
///
/// These two functions are the escrow-side half of a delivery confirmation:
/// `delivery_contract::confirm_delivery` is the only caller that can also
/// advance the `DeliveryRecord` to `Delivered` and award the driver their
/// reputation points. When they were reachable by `caller == record.recipient`
/// alone, a recipient could invoke them straight on the escrow contract and
/// take the funds owed for a delivery without ever confirming it. The escrow
/// then sits in `Released`, so the later `confirm_delivery` call panics inside
/// `mark_holdback_escrow` (which requires `Locked`), permanently stranding the
/// delivery in `InTransit` and permanently denying the driver the reputation
/// they earned for the job.
///
/// The fix mirrors how `identity_reputation_contract` restricts score updates
/// (`is_authorized_contract`, Issue #465) and how `freeze_funds` pins its
/// caller to the configured dispute contract: the caller must be the
/// configured `delivery_contract`, or a protocol admin, who keeps a recovery
/// path for escrows that would otherwise be stuck.
///
/// Following the optional-integration pattern already used by
/// `verify_delivery_if_configured` (Issue #295), an unconfigured deployment
/// falls back to the legacy `record.recipient` rule. Without a delivery
/// contract there is no confirmation state machine for a recipient to strand,
/// so the bypass has nothing to strand; deployments that do run the delivery
/// lifecycle are protected as soon as they call `set_delivery_contract`.
fn require_delivery_lifecycle_caller(env: &Env, caller: &Address, record: &EscrowRecord) {
    if is_admin(env, caller) {
        return;
    }
    match get_delivery_contract(env) {
        // Configured: only the delivery contract may drive this transition.
        Some(delivery_contract) => {
            if *caller != delivery_contract {
                panic_with_error!(env, FaniLabError::Unauthorized);
            }
        }
        // Not configured: preserve the pre-existing recipient path.
        None => {
            if *caller != record.recipient {
                panic_with_error!(env, FaniLabError::Unauthorized);
            }
        }
    }
}

/// Transfer `amount` to the driver, honoring the payout destination and the
/// driver's preferred payout asset.
///
/// **Payout destination (Issue #842):** when `payout_address` is `Some`, it is
/// the `EscrowPayoutAddress` snapshot recorded at escrow creation
/// (`create_escrow` / `create_escrows_batch`) and is used verbatim. A later
/// `fleet_management_contract::admin_force_update_treasury` therefore only
/// affects escrows created *after* the update — it never redirects an escrow
/// whose destination was already snapshotted. Only when no snapshot exists
/// (e.g. a fleet-less escrow, or a fleet escrow created before the snapshot
/// was persisted) is `get_payout_address` queried live at settlement time.
///
/// **Asset preference (Issue #841):** the driver's preferred asset is *not*
/// snapshotted at funding. `get_driver_preference` is queried here, at
/// settlement time, so a preference change made after an escrow was funded
/// still applies to that escrow. When no preference is set (or the preference
/// equals the escrow token) the escrow token is paid out directly; clearing a
/// preference restores that default-token path. The preference selects the
/// *asset* only — the destination address is still the snapshotted payout
/// address (or the live fleet treasury lookup above), so fleet treasury
/// routing and asset selection are independent.
#[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
fn payout_driver(
    env: &Env,
    token: &Address,
    driver: &Address,
    amount: i128,
    fleet_management_addr: Option<&Address>,
    fleet_id: Option<u64>,
    payout_address: Option<Address>,
) {
    if amount <= 0 {
        // A non-positive payout is defensively skipped (a zero/negative transfer
        // would be wasteful or rejected), but the caller (`settle_escrow_funds`
        // / `settle_holdback_escrow`) still reports the computed `driver_amount`
        // in the `escrow_released` event and marks the escrow `Released`. Emit a
        // distinct event so a skipped payout is observable off-chain instead of
        // being indistinguishable from a completed transfer (Issue #291).
        env.events().publish(
            (Symbol::new(&env, "escrow_payout_skipped"),),
            (driver.clone(), amount),
        );
        return;
    }

    let payout_was_snapshotted = payout_address.is_some();
    let mut payout_address = payout_address.unwrap_or_else(|| driver.clone());

    if !payout_was_snapshotted {
        if let (Some(fleet_addr), Some(fid)) = (fleet_management_addr, fleet_id) {
            let treasury: Address = env.invoke_contract(
                fleet_addr,
                &Symbol::new(env, "get_payout_address"),
                soroban_sdk::vec![env, driver.into_val(env), fid.into_val(env)],
            );
            payout_address = treasury;
        }
    }

    if let Some(settlement_addr) = get_settlement_contract(env) {
        let preferred_asset: Option<Address> = env.invoke_contract(
            &settlement_addr,
            &Symbol::new(env, "get_driver_preference"),
            soroban_sdk::vec![env, driver.into_val(env)],
        );

        if let Some(preferred_asset) = preferred_asset {
            if preferred_asset != token.clone() {
                let slippage_tolerance_bps: u32 = load_protocol_config(env).slippage_tolerance_bps;
                let min_amount_out =
                    amount.saturating_mul(10000 - slippage_tolerance_bps as i128) / 10000;
                let deadline = env
                    .ledger()
                    .timestamp()
                    .saturating_add(shared_types::SETTLEMENT_SWAP_DEADLINE_WINDOW_SECONDS);
                token::Client::new(env, token).transfer(
                    &env.current_contract_address(),
                    &settlement_addr,
                    &amount,
                );
                let _: () = env.invoke_contract(
                    &settlement_addr,
                    &Symbol::new(env, "execute_settlement_swap"),
                    soroban_sdk::vec![
                        env,
                        env.current_contract_address().into_val(env),
                        token.into_val(env),
                        preferred_asset.into_val(env),
                        payout_address.into_val(env),
                        amount.into_val(env),
                        min_amount_out.into_val(env),
                        deadline.into_val(env),
                    ],
                );
                return;
            }
        }
    }

    token::Client::new(env, token).transfer(
        &env.current_contract_address(),
        &payout_address,
        &amount,
    );
}

/// Pay `driver_amount` to the driver and `platform_fee` to the admin. The
/// caller is responsible for computing these from the *effective*
/// (volume-discounted) fee before incrementing the sender's volume, so the
/// amounts that move on-chain match the ones the caller reports in its event
/// (Issue #190).
fn settle_escrow_funds(
    env: &Env,
    delivery_id: u64,
    record: &EscrowRecord,
    fleet_management_addr: Option<Address>,
    driver_amount: i128,
    platform_fee: i128,
) {
    payout_driver(
        env,
        &record.token,
        &record.driver,
        driver_amount,
        fleet_management_addr.as_ref(),
        record.fleet_id,
        env.storage()
            .persistent()
            .get(&DataKey::EscrowPayoutAddress(delivery_id)),
    );

    if platform_fee > 0 {
        let admin: Address = env
            .storage()
            .instance()
            .get(&StorageKey::Admin)
            .expect("Not initialized");
        token::Client::new(env, &record.token).transfer(
            &env.current_contract_address(),
            &admin,
            &platform_fee,
        );
    }
}

/// Shared settlement logic for moving an escrow out of `Holdback` into
/// `Released` and paying the driver (minus the platform fee). Used by both
/// the recipient/admin-initiated `release_holdback_escrow` and the
/// permissionless `release_expired_holdback` (Issue #192) — the only
/// difference between the two call sites is which authorization/timing
/// checks are performed before this runs. Returns `(driver_amount,
/// platform_fee)` so each caller can emit its own event.
fn settle_holdback_escrow(env: &Env, delivery_id: u64, mut record: EscrowRecord) -> (i128, i128) {
    // Balance verification guard: confirm contract holds sufficient funds before transfer
    let contract_balance =
        token::Client::new(env, &record.token).balance(&env.current_contract_address());
    if contract_balance < record.amount {
        panic_with_error!(env, FaniLabError::InsufficientFunds);
    }

    let base_fee_bps: u32 = env
        .storage()
        .instance()
        .get::<_, ProtocolConfig>(&StorageKey::ProtocolConfig)
        .map(|config| config.platform_fee_bps)
        .unwrap_or(0);

    let sender_volume = EscrowContract::get_sender_volume(env.clone(), record.sender.clone());
    let effective_fee_bps = get_effective_fee_bps(env, base_fee_bps, sender_volume);
    let platform_fee = calculate_fee(record.amount, effective_fee_bps);
    let driver_amount = record.amount.saturating_sub(platform_fee);

    let sender_volume_key = DataKey::SenderVolume(record.sender.clone());
    env.storage()
        .persistent()
        .set(&sender_volume_key, &sender_volume.saturating_add(1));
    // Issue #460: the sender volume drives the volume-tier fee discount, so a
    // silently expired entry would wipe an active sender's accrued discount.
    // Every write must therefore extend the entry's TTL.
    env.storage().persistent().extend_ttl(
        &sender_volume_key,
        ttl::LEDGER_TTL_THRESHOLD,
        ttl::LEDGER_TTL_EXTEND_TO,
    );

    // Effects (state) are committed before the interaction (transfer)
    // below, per checks-effects-interactions.
    record.status = EscrowStatus::Released;
    save_escrow(env, delivery_id, &record);
    // Issue #828: the escrow has left `Holdback`; drop its snapshotted
    // recovery deadline.
    env.storage()
        .persistent()
        .remove(&DataKey::HoldbackDeadline(delivery_id));

    let total_locked_key = DataKey::TotalLocked(record.token.clone());
    let current_total: i128 = env
        .storage()
        .persistent()
        .get(&total_locked_key)
        .unwrap_or(0);
    env.storage().persistent().set(
        &total_locked_key,
        &current_total.saturating_sub(record.amount),
    );

    let fleet_management = get_fleet_management_contract(env);
    settle_escrow_funds(env, delivery_id, &record, fleet_management, driver_amount, platform_fee);

    (driver_amount, platform_fee)
}

fn save_escrow(env: &Env, delivery_id: u64, record: &EscrowRecord) {
    let key = escrow_key(delivery_id);
    env.storage().persistent().set(&key, record);
    env.storage().persistent().extend_ttl(
        &key,
        ttl::LEDGER_TTL_THRESHOLD,
        ttl::LEDGER_TTL_EXTEND_TO,
    );
}

fn load_escrow(env: &Env, delivery_id: u64) -> EscrowRecord {
    let key = escrow_key(delivery_id);
    let record: EscrowRecord = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| panic_with_error!(env, FaniLabError::DeliveryNotFound));
    env.storage().persistent().extend_ttl(
        &key,
        ttl::LEDGER_TTL_THRESHOLD,
        ttl::LEDGER_TTL_EXTEND_TO,
    );
    record
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    PendingAdmin,
    SettlementContract,
    PendingSettlementContract,
    EscrowIndex(Address, u32, u32),
    EscrowIndexLen(Address, u32),
    EscrowPayoutAddress(u64),
    Paused,
    FleetManagementContract,
    DisputeResolutionContract,
    IdentityReputationContract,
    /// Optional delivery_contract address used by create_escrow /
    /// create_escrows_batch to cross-verify that a delivery record exists and
    /// that recipient / driver match before locking funds (Issue #295).
    /// When absent the check is skipped so existing deployments and tests that
    /// do not wire up the delivery contract continue to work unchanged.
    DeliveryContract,
    PendingDeliveryContract,
    /// Track total locked value per token
    TotalLocked(Address),
    /// Sender volume counter: a `u32` count of completed settlements for the
    /// sender, incremented by one on each successful settlement (Issue #840).
    /// It is **not** a token amount or a value total — the escrow `amount`
    /// never contributes to it. Incremented by `release_escrow`,
    /// `resolve_dispute` (driver-release branch), `resolve_dispute_split`,
    /// `release_holdback_escrow`, and `release_expired_holdback`; refunds
    /// (`refund_escrow`, `reclaim_expired_escrow`, the refund branch of
    /// `resolve_dispute`) do not increment it.
    SenderVolume(Address),
    /// Store tier configuration (volume threshold -> discount bps). Each
    /// `volume_threshold` is compared against the sender's `SenderVolume`
    /// completed-settlement count, not against token amounts (Issue #840).
    VolumeTiers,
    /// Admin-configurable window (seconds) an escrow may sit in `Holdback`
    /// before `release_expired_holdback` may settle it to the driver
    /// permissionlessly. Falls back to `DEFAULT_HOLDBACK_WINDOW_SECONDS`
    /// when unset (Issue #192).
    HoldbackWindow,
    /// Snapshot of the recovery deadline (ledger timestamp) for an escrow in
    /// `Holdback`, captured when it entered `Holdback` (Issue #828).
    ///
    /// Timing configuration changes (`set_holdback_window`) apply only to
    /// escrows that enter `Holdback` afterwards; records already waiting keep
    /// the deadline stored here. Pre-existing `Holdback` records written before
    /// this key existed have no entry: on first read the deadline is derived
    /// from `holdback_started_at` + the current window and written back, so
    /// storage stays compatible without a migration.
    HoldbackDeadline(u64),
}

/// Bounded-page index layout: each owner/kind pair stores its delivery IDs in
/// fixed-size pages of `INDEX_PAGE` entries under `EscrowIndex(owner, kind,
/// page)`, with the total count kept in `EscrowIndexLen(owner, kind)`. Reads
/// walk only the pages covering the requested offset/limit window instead of
/// loading the whole index vector.
const INDEX_PAGE: u32 = 64;
#[rustfmt::skip]
fn index_push(env: &Env, owner: &Address, kind: u32, id: u64) {
    let len_key = DataKey::EscrowIndexLen(owner.clone(), kind);
    let len: u32 = env.storage().persistent().get(&len_key).unwrap_or(0);
    let key = DataKey::EscrowIndex(owner.clone(), kind, len / INDEX_PAGE);
    let mut page: soroban_sdk::Vec<u64> = env.storage().persistent().get(&key)
        .unwrap_or_else(|| soroban_sdk::Vec::new(env));
    page.push_back(id);
    env.storage().persistent().set(&key, &page);
    env.storage().persistent().set(&len_key, &(len + 1));
}

#[rustfmt::skip]
fn index_page(env: &Env, owner: Address, kind: u32, offset: u32, limit: u32) -> soroban_sdk::Vec<u64> {
    let len: u32 = env.storage().persistent()
        .get(&DataKey::EscrowIndexLen(owner.clone(), kind)).unwrap_or(0);
    let mut out = soroban_sdk::Vec::new(env);
    let end = len.min(offset.saturating_add(limit.min(100)));
    for i in offset.min(len)..end {
        let page: soroban_sdk::Vec<u64> = env.storage().persistent()
            .get(&DataKey::EscrowIndex(owner.clone(), kind, i / INDEX_PAGE))
            .unwrap_or_else(|| soroban_sdk::Vec::new(env));
        if let Some(id) = page.get(i % INDEX_PAGE) { out.push_back(id); }
    }
    out
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum EscrowError {
    InvalidFee = 5,
    InvalidToken = 6,
    InvalidAmount = 7,
    NoPendingSettlementChange = 8,
    InvalidDriver = 10,
    InvalidParties = 11,
    /// A batch operation (`create_escrows_batch`) exceeded `MAX_BATCH_SIZE`.
    BatchTooLarge = 12,
    InvalidSlippageTolerance = 13,
    /// `confirm_settlement_contract` was called but no proposal is pending.
    NoPendingContractChange = 14,
    /// `confirm_settlement_contract` was called before the timelock elapsed.
    ContractChangeTimelockNotElapsed = 15,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeUpdated {
    pub old_fee: u32,
    pub new_fee: u32,
}

/// Payload of the `slippage_tolerance_updated` event published by
/// `escrow_contract::update_slippage_tolerance` (Issue #469).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlippageToleranceUpdated {
    pub old_slippage_bps: u32,
    pub new_slippage_bps: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolInitialized {
    pub admin: Address,
    pub token: Address,
    pub platform_fee_bps: u32,
    pub protocol_version: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementContractUpdated {
    pub old_address: Option<Address>,
    pub new_address: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingSettlementContract {
    pub settlement_contract: Address,
    pub activates_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementContractChangeProposed {
    pub old_address: Option<Address>,
    pub proposed_address: Address,
    pub activates_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VolumeTier {
    pub volume_threshold: u32,
    pub discount_bps: u32,
}

#[contract]
pub struct EscrowContract;

#[contractimpl]
impl EscrowContract {
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn init(env: Env, admin: Address, token: Address, platform_fee_bps: u32) {
        if env.storage().instance().has(&StorageKey::Admin) {
            panic_with_error!(&env, FaniLabError::AlreadyInitialized);
        }
        admin.require_auth();
        if platform_fee_bps > constants::MAX_PLATFORM_FEE_BPS {
            panic_with_error!(&env, EscrowError::InvalidFee);
        }
        validate_token_contract(&env, &token);
        env.storage().instance().set(&StorageKey::Admin, &admin);
        save_protocol_config(
            &env,
            &ProtocolConfig {
                token: token.clone(),
                platform_fee_bps,
                protocol_version: constants::PROTOCOL_VERSION,
                slippage_tolerance_bps: 500, // Default 5% slippage tolerance
            },
        );

        env.events().publish(
            (events::protocol_initialized(&env),),
            ProtocolInitialized {
                admin,
                token,
                platform_fee_bps,
                protocol_version: constants::PROTOCOL_VERSION,
            },
        );

        extend_instance_ttl(&env);
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn update_platform_fee(env: Env, admin: Address, new_fee_bps: u32) {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if admin != stored_admin {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        admin.require_auth();
        if new_fee_bps > constants::MAX_PLATFORM_FEE_BPS {
            panic_with_error!(&env, EscrowError::InvalidFee);
        }
        let mut config = load_protocol_config(&env);
        let old_fee = config.platform_fee_bps;
        config.platform_fee_bps = new_fee_bps;
        save_protocol_config(&env, &config);
        env.events().publish(
            (events::fee_updated(&env),),
            FeeUpdated {
                old_fee,
                new_fee: new_fee_bps,
            },
        );

        extend_instance_ttl(&env);
    }

    pub fn get_platform_fee(env: Env) -> u32 {
        load_protocol_config(&env).platform_fee_bps
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized))
    }

    pub fn get_token(env: Env) -> Address {
        load_protocol_config(&env).token
    }

    pub fn get_protocol_version(env: Env) -> u32 {
        load_protocol_config(&env).protocol_version
    }

    /// Update the protocol slippage tolerance (basis points). Publishes a
    /// `slippage_tolerance_updated` event carrying the previous and the new
    /// value so subgraph indexers can track constraint history (Issue #469).
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn update_slippage_tolerance(env: Env, admin: Address, new_slippage_bps: u32) {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if admin != stored_admin {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        admin.require_auth();
        if new_slippage_bps > constants::MAX_SLIPPAGE_TOLERANCE_BPS {
            panic_with_error!(&env, EscrowError::InvalidSlippageTolerance);
        }
        let mut config = load_protocol_config(&env);
        let old_slippage_bps = config.slippage_tolerance_bps;
        config.slippage_tolerance_bps = new_slippage_bps;
        save_protocol_config(&env, &config);
        env.events().publish(
            (events::slippage_tolerance_updated(&env),),
            SlippageToleranceUpdated {
                old_slippage_bps,
                new_slippage_bps,
            },
        );
        extend_instance_ttl(&env);
    }

    pub fn get_slippage_tolerance(env: Env) -> u32 {
        load_protocol_config(&env).slippage_tolerance_bps
    }

    /// Propose a new settlement_contract address. The change does not take
    /// effect immediately: it becomes eligible for confirmation only after
    /// `SETTLEMENT_CONTRACT_TIMELOCK_SECONDS` have elapsed, via
    /// `confirm_settlement_contract`. This prevents a compromised or
    /// malicious admin key from silently redirecting every driver payout to
    /// an attacker-controlled contract with no warning. Proposing again
    /// before confirmation overwrites the pending change and restarts the
    /// timelock.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_settlement_contract(env: Env, admin: Address, settlement_contract: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        let old_address = get_settlement_contract(&env);

        let activates_at = env
            .ledger()
            .timestamp()
            .saturating_add(constants::SETTLEMENT_CONTRACT_TIMELOCK_SECONDS);
        let pending = PendingSettlementContract {
            settlement_contract: settlement_contract.clone(),
            activates_at,
        };
        env.storage()
            .instance()
            .set(&DataKey::PendingSettlementContract, &pending);
        extend_instance_ttl(&env);

        env.events().publish(
            (events::settlement_contract_proposed(&env),),
            SettlementContractChangeProposed {
                old_address,
                proposed_address: settlement_contract,
                activates_at,
            },
        );
    }

    /// Apply a previously proposed settlement_contract change once its
    /// timelock has elapsed.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn confirm_settlement_contract(env: Env, admin: Address) {
        admin.require_auth();
        require_admin(&env, &admin);

        let pending: PendingSettlementContract = env
            .storage()
            .instance()
            .get(&DataKey::PendingSettlementContract)
            .unwrap_or_else(|| panic_with_error!(&env, EscrowError::NoPendingSettlementChange));

        if env.ledger().timestamp() < pending.activates_at {
            panic_with_error!(&env, FaniLabError::TimelockNotElapsed);
        }

        let old_address = get_settlement_contract(&env);
        env.storage()
            .instance()
            .set(&DataKey::SettlementContract, &pending.settlement_contract);
        env.storage()
            .instance()
            .remove(&DataKey::PendingSettlementContract);
        extend_instance_ttl(&env);

        env.events().publish(
            (events::settlement_contract_updated(&env),),
            SettlementContractUpdated {
                old_address,
                new_address: pending.settlement_contract,
            },
        );
    }

    /// Return the pending settlement_contract change, if any, so off-chain
    /// clients can display the upcoming payout-routing change during its
    /// timelock window.
    pub fn get_pending_settlement_contract(env: Env) -> Option<PendingSettlementContract> {
        env.storage()
            .instance()
            .get(&DataKey::PendingSettlementContract)
    }

    pub fn get_settlement_contract(env: Env) -> Option<Address> {
        get_settlement_contract(&env)
    }

    // Issue #90: allow an admin to unset a previously configured settlement_contract.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 28 but remains functional
    pub fn clear_settlement_contract(env: Env, admin: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        env.storage()
            .instance()
            .remove(&DataKey::SettlementContract);
        env.storage()
            .instance()
            .remove(&DataKey::PendingSettlementContract);
        extend_instance_ttl(&env);
        env.events().publish(
            (Symbol::new(&env, "settlement_contract_cleared"),),
            (admin, env.ledger().timestamp()),
        );
    }

    pub fn set_fleet_management_contract(env: Env, admin: Address, fleet_contract: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        env.storage()
            .instance()
            .set(&DataKey::FleetManagementContract, &fleet_contract);
        extend_instance_ttl(&env);
    }

    pub fn get_fleet_management_contract(env: Env) -> Option<Address> {
        get_fleet_management_contract(&env)
    }

    /// Issue #239: allow an admin to unset a previously configured
    /// fleet_management_contract, mirroring `clear_settlement_contract`.
    /// After clearing, `get_fleet_management_contract` returns `None` and the
    /// `if let (Some(fleet_addr), Some(fid))` guard in `payout_driver` falls
    /// through, so payouts for fleet-linked escrows go directly to the driver
    /// instead of routing through a cross-contract `get_payout_address` call.
    /// Clearing when nothing is configured is a no-op that still succeeds,
    /// matching `clear_settlement_contract`.
    ///
    /// Decision on `set_dispute_resolution_contract` (per issue #239): no
    /// `clear_dispute_resolution_contract` is provided. `freeze_funds` pins
    /// its caller to the configured dispute contract and reads that address
    /// via `NotInitialized`-on-absent, so unsetting it would permanently
    /// disable the protocol's ability to freeze a suspicious escrow. The
    /// intended remedy for a bad dispute contract is to repoint it with
    /// `set_dispute_resolution_contract`, not to remove the integration.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 28 but remains functional
    pub fn clear_fleet_management_contract(env: Env, admin: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        env.storage()
            .instance()
            .remove(&DataKey::FleetManagementContract);
        extend_instance_ttl(&env);
        env.events().publish(
            (Symbol::new(&env, "fleet_management_contract_cleared"),),
            (admin, env.ledger().timestamp()),
        );
    }

    pub fn set_dispute_resolution_contract(env: Env, admin: Address, dispute_contract: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        env.storage()
            .instance()
            .set(&DataKey::DisputeResolutionContract, &dispute_contract);
        extend_instance_ttl(&env);
    }

    pub fn get_dispute_resolution_contract(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .get(&DataKey::DisputeResolutionContract)
    }

    pub fn set_identity_reputation_contract(env: Env, admin: Address, identity_contract: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        env.storage()
            .instance()
            .set(&DataKey::IdentityReputationContract, &identity_contract);
        extend_instance_ttl(&env);
    }

    pub fn get_identity_contract(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .get(&DataKey::IdentityReputationContract)
    }

    /// Propose the delivery contract address used by `create_escrow` and
    /// `create_escrows_batch` to cross-verify that a delivery record exists and
    /// that the supplied recipient/driver match before locking funds (Issue #295).
    ///
    /// The check is **optional**: when no delivery contract is configured the
    /// verification is skipped entirely, so existing deployments and tests that
    /// do not wire up the delivery contract continue to work unchanged — matching
    /// the optional integration pattern used by the fleet-management and
    /// settlement integrations.
    ///
    /// Only an admin may propose this change. It takes effect after a
    /// three-day review period and separate confirmation.
    pub fn set_delivery_contract(env: Env, admin: Address, delivery_contract: Address) {
        admin.require_auth();
        require_admin(&env, &admin);
        let activates_at = env
            .ledger()
            .timestamp()
            .saturating_add(shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS);
        env.storage().instance().set(
            &DataKey::PendingDeliveryContract,
            &PendingPeerContractChange {
                address: delivery_contract.clone(),
                proposed_by: admin,
                activates_at,
            },
        );
        extend_instance_ttl(&env);
        env.events().publish(
            (Symbol::new(&env, "delivery_contract_change_proposed"),),
            (delivery_contract, activates_at),
        );
    }

    #[allow(deprecated)]
    pub fn confirm_delivery_contract(env: Env) {
        let pending: PendingPeerContractChange = env
            .storage()
            .instance()
            .get(&DataKey::PendingDeliveryContract)
            .unwrap_or_else(|| panic_with_error!(&env, EscrowError::NoPendingContractChange));
        if env.ledger().timestamp() < pending.activates_at {
            panic_with_error!(&env, EscrowError::ContractChangeTimelockNotElapsed);
        }
        env.storage()
            .instance()
            .set(&DataKey::DeliveryContract, &pending.address);
        env.storage()
            .instance()
            .remove(&DataKey::PendingDeliveryContract);
        extend_instance_ttl(&env);
        env.events().publish(
            (Symbol::new(&env, "delivery_contract_updated"),),
            (pending.proposed_by, pending.address),
        );
    }

    pub fn get_pending_delivery_contract(env: Env) -> Option<PendingPeerContractChange> {
        env.storage()
            .instance()
            .get(&DataKey::PendingDeliveryContract)
    }

    /// Return the configured delivery contract address, if any.
    /// `None` means delivery verification is disabled (see `set_delivery_contract`).
    pub fn get_delivery_contract(env: Env) -> Option<Address> {
        get_delivery_contract(&env)
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn propose_admin(env: Env, current_admin: Address, new_admin: Address) {
        current_admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if stored_admin != current_admin {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        extend_instance_ttl(&env);
        env.events()
            .publish((events::admin_proposed(&env),), (current_admin, new_admin));
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn cancel_admin_proposal(env: Env, current_admin: Address) {
        current_admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if stored_admin != current_admin {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let pending_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::InvalidState));
        env.storage().instance().remove(&DataKey::PendingAdmin);
        extend_instance_ttl(&env);
        env.events().publish(
            (events::admin_proposal_cancelled(&env),),
            (current_admin, pending_admin),
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn accept_admin(env: Env, new_admin: Address) {
        new_admin.require_auth();
        let pending: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::InvalidState));
        if pending != new_admin {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let old_admin: Address = env
            .storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        env.storage().instance().set(&StorageKey::Admin, &new_admin);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        extend_instance_ttl(&env);
        env.events()
            .publish((events::admin_transferred(&env),), (old_admin, new_admin));
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_paused(env: Env, admin: Address, paused: bool) {
        admin.require_auth();
        require_admin(&env, &admin);
        env.storage().instance().set(&DataKey::Paused, &paused);
        // The paused flag lives in instance storage and is read fail-open
        // (`is_protocol_paused` → `unwrap_or(false)`), so this write is the
        // one that most needs to outlast a quiet period — precisely when a
        // paused protocol has stopped all the escrow activity that would
        // otherwise keep the instance entry alive. See Issue #299.
        extend_instance_ttl(&env);
        env.events().publish(
            (events::protocol_pause_status_changed(&env),),
            (admin, paused),
        );
    }

    pub fn is_paused(env: Env) -> bool {
        is_protocol_paused(&env)
    }

    // ── Escrow lifecycle ──────────────────────────────────────────────────────

    #[allow(deprecated)]
    // events().publish() is deprecated in SDK 27.0.0 but still functional
    // 7 domain parameters (+ env) are all independently meaningful to callers;
    // bundling them into a struct would be a breaking change to a public,
    // already-integrated entry point for no safety benefit.
    #[allow(clippy::too_many_arguments)]
    pub fn create_escrow(
        env: Env,
        sender: Address,
        recipient: Address,
        driver: Address,
        delivery_id: u64,
        token: Address,
        amount: i128,
        fleet_id: Option<u64>,
    ) {
        sender.require_auth();
        require_not_paused(&env);
        if sender == recipient {
            panic_with_error!(&env, EscrowError::InvalidParties);
        }
        if driver == sender || driver == recipient {
            panic_with_error!(&env, EscrowError::InvalidDriver);
        }
        if amount <= 0 {
            panic_with_error!(&env, EscrowError::InvalidAmount);
        }
        if env.storage().persistent().has(&escrow_key(delivery_id)) {
            panic_with_error!(&env, FaniLabError::DuplicateDelivery);
        }
        let config = load_protocol_config(&env);
        if token != config.token {
            panic_with_error!(&env, EscrowError::InvalidToken);
        }
        validate_token_contract(&env, &token);
        // Issue #295: when a delivery contract is configured, cross-call it to
        // confirm the delivery exists and that the supplied recipient/driver
        // match the delivery record. Skipped when unconfigured so existing
        // deployments and tests continue to work unchanged.
        verify_delivery_if_configured(&env, delivery_id, &recipient, &driver);
        // Snapshot the fleet payout destination at creation time (Issue #842).
        // `payout_driver` honors this stored `EscrowPayoutAddress` verbatim, so
        // a later `admin_force_update_treasury` changes only the destination of
        // escrows created afterwards — it does not redirect this escrow.
        let payout_address: Option<Address> = if let (Some(fleet_addr), Some(fid)) =
            (get_fleet_management_contract(&env), fleet_id)
        {
            Some(env.invoke_contract(
                &fleet_addr,
                &Symbol::new(&env, "get_payout_address"),
                soroban_sdk::vec![&env, driver.clone().into_val(&env), fid.into_val(&env)],
            ))
        } else {
            None
        };

        token::Client::new(&env, &token).transfer(&sender, env.current_contract_address(), &amount);
        let record_token_clone = token.clone();
        let created_at = env.ledger().timestamp();
        let expires_at = created_at.saturating_add(constants::DEFAULT_ESCROW_EXPIRY_SECONDS);
        save_escrow(
            &env,
            delivery_id,
            &EscrowRecord {
                delivery_id,
                sender: sender.clone(),
                recipient: recipient.clone(),
                driver: driver.clone(),
                token,
                amount,
                status: EscrowStatus::Locked,
                created_at,
                expires_at: Some(expires_at),
                disputed_by: None,
                disputed_at: None,
                holdback_started_at: None,
                fleet_id,
            },
        );
        if let Some(payout_address) = payout_address {
            let payout_key = DataKey::EscrowPayoutAddress(delivery_id);
            env.storage().persistent().set(&payout_key, &payout_address);
            env.storage().persistent().extend_ttl(
                &payout_key,
                ttl::LEDGER_TTL_THRESHOLD,
                ttl::LEDGER_TTL_EXTEND_TO,
            );
        }

        index_push(&env, &sender, 0, delivery_id);
        index_push(&env, &recipient, 1, delivery_id);
        index_push(&env, &driver, 2, delivery_id);

        let token_for_tracking = record_token_clone.clone();
        let total_locked_key = DataKey::TotalLocked(token_for_tracking.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);
        env.storage()
            .persistent()
            .set(&total_locked_key, &current_total.saturating_add(amount));

        env.events().publish(
            (events::escrow_funded(&env),),
            shared_types::EscrowFundedEvent {
                delivery_id,
                sender,
                token: record_token_clone,
                amount,
            },
        );
    }

    /// Create multiple escrows in a single transaction.  Sender must authorize.
    /// Takes a list of (delivery_id, driver, amount, fleet_id) tuples. All escrows use the
    /// configured protocol token. Returns the count of escrows created.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn create_escrows_batch(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        escrow_list: soroban_sdk::Vec<(u64, Address, i128, Option<u64>)>,
    ) -> u32 {
        sender.require_auth();
        require_not_paused(&env);

        if sender == recipient {
            panic_with_error!(&env, EscrowError::InvalidParties);
        }

        if escrow_list.len() > constants::MAX_BATCH_SIZE {
            panic_with_error!(&env, EscrowError::BatchTooLarge);
        }

        // Every escrow in the batch uses the configured protocol token; reject a
        // foreign token before any transfer is attempted, mirroring create_escrow.
        if token != load_protocol_config(&env).token {
            panic_with_error!(&env, EscrowError::InvalidToken);
        }

        let mut count = 0u32;
        let mut batch_total: i128 = 0;
        for i in 0..escrow_list.len() {
            if let Some((delivery_id, driver, amount, fleet_id)) = escrow_list.get(i) {
                if driver == sender || driver == recipient {
                    panic_with_error!(&env, EscrowError::InvalidDriver);
                }
                if amount <= 0 {
                    panic_with_error!(&env, EscrowError::InvalidAmount);
                }
                if env.storage().persistent().has(&escrow_key(delivery_id)) {
                    panic_with_error!(&env, FaniLabError::DuplicateDelivery);
                }
                // Issue #295: same optional delivery-verification check as
                // create_escrow — skipped when no delivery contract is configured.
                verify_delivery_if_configured(&env, delivery_id, &recipient, &driver);

                // Issue #378: snapshot the fleet payout address at creation time,
                // mirroring create_escrow. Without this, batch-created escrows
                // resolve the payout address live during settlement, which means
                // a driver who switches fleets after escrow creation will have
                // funds routed to their new fleet instead of the one that was
                // active at the time the escrow was locked — breaking accounting
                // invariants and diverging from create_escrow behaviour.
                let payout_address: Option<Address> =
                    if let (Some(fleet_addr), Some(fid)) =
                        (get_fleet_management_contract(&env), fleet_id)
                    {
                        Some(env.invoke_contract(
                            &fleet_addr,
                            &Symbol::new(&env, "get_payout_address"),
                            soroban_sdk::vec![
                                &env,
                                driver.clone().into_val(&env),
                                fid.into_val(&env),
                            ],
                        ))
                    } else {
                        None
                    };

                token::Client::new(&env, &token).transfer(
                    &sender,
                    env.current_contract_address(),
                    &amount,
                );
                batch_total = batch_total.saturating_add(amount);
                let created_at = env.ledger().timestamp();
                let expires_at =
                    created_at.saturating_add(constants::DEFAULT_ESCROW_EXPIRY_SECONDS);
                save_escrow(
                    &env,
                    delivery_id,
                    &EscrowRecord {
                        delivery_id,
                        sender: sender.clone(),
                        recipient: recipient.clone(),
                        driver: driver.clone(),
                        token: token.clone(),
                        amount,
                        status: EscrowStatus::Locked,
                        created_at,
                        expires_at: Some(expires_at),
                        disputed_by: None,
                        disputed_at: None,
                        holdback_started_at: None,
                        fleet_id,
                    },
                );

                // Persist the snapshotted payout address so settle_escrow_funds
                // uses it instead of resolving live at settlement time.
                if let Some(addr) = payout_address {
                    let payout_key = DataKey::EscrowPayoutAddress(delivery_id);
                    env.storage().persistent().set(&payout_key, &addr);
                    env.storage().persistent().extend_ttl(
                        &payout_key,
                        ttl::LEDGER_TTL_THRESHOLD,
                        ttl::LEDGER_TTL_EXTEND_TO,
                    );
                }
                index_push(&env, &sender, 0, delivery_id);
                index_push(&env, &recipient, 1, delivery_id);
                index_push(&env, &driver, 2, delivery_id);

                env.events().publish(
                    (events::escrow_funded(&env),),
                    shared_types::EscrowFundedEvent {
                        delivery_id,
                        sender: sender.clone(),
                        token: token.clone(),
                        amount,
                    },
                );
                count += 1;
            }
        }

        // Maintain the TotalLocked fund-accounting invariant (Issue #188):
        // batch-created escrows must count toward TotalLocked exactly like
        // single-escrow creates, otherwise sweep_untracked_balance would treat
        // the batch funds as untracked surplus and drain them. A batch shares
        // one token, so accumulate in the loop and do a single read-modify-
        // write here instead of one storage round-trip per element.
        let total_locked_key = DataKey::TotalLocked(token.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);
        env.storage().persistent().set(
            &total_locked_key,
            &current_total.saturating_add(batch_total),
        );

        count
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn mark_holdback_escrow(env: Env, caller: Address, delivery_id: u64) {
        caller.require_auth();
        require_not_paused(&env);
        let mut record = load_escrow(&env, delivery_id);
        // Issue #448: restrict caller to delivery_contract ONLY, completely
        // removing direct recipient authorization to prevent stranding delivery
        // records in InTransit and denying driver reputation increases.
        let delivery_contract = get_delivery_contract(&env)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if caller != delivery_contract {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        if record.status != EscrowStatus::Locked {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        let timestamp = env.ledger().timestamp();
        record.status = EscrowStatus::Holdback;
        record.holdback_started_at = Some(timestamp);
        save_escrow(&env, delivery_id, &record);
        // Issue #828: snapshot the recovery deadline at the moment the escrow
        // enters `Holdback` so later `set_holdback_window` changes (shorter or
        // longer) only affect escrows that enter `Holdback` afterwards.
        let deadline = timestamp.saturating_add(get_holdback_window(&env));
        let deadline_key = DataKey::HoldbackDeadline(delivery_id);
        env.storage().persistent().set(&deadline_key, &deadline);
        env.storage().persistent().extend_ttl(
            &deadline_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.events().publish(
            (Symbol::new(&env, "escrow_holdback_marked"), delivery_id),
            (caller, timestamp),
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn release_escrow(env: Env, caller: Address, delivery_id: u64) {
        caller.require_auth();
        require_not_paused(&env);
        let mut record = load_escrow(&env, delivery_id);
        // Issue #466: only the configured delivery_contract (via
        // `confirm_delivery`) or an admin may drive this transition. Allowing
        // the recipient through here let them take the funds without ever
        // confirming the delivery, permanently stranding the delivery record
        // and denying the driver their reputation.
        require_delivery_lifecycle_caller(&env, &caller, &record);
        if record.status != EscrowStatus::Locked {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        // Balance verification guard: confirm contract holds sufficient funds before transfer
        let contract_balance =
            token::Client::new(&env, &record.token).balance(&env.current_contract_address());
        if contract_balance < record.amount {
            panic_with_error!(&env, FaniLabError::InsufficientFunds);
        }

        let base_fee_bps: u32 = env
            .storage()
            .instance()
            .get::<_, ProtocolConfig>(&StorageKey::ProtocolConfig)
            .map(|config| config.platform_fee_bps)
            .unwrap_or(0);

        let sender_volume = Self::get_sender_volume(env.clone(), record.sender.clone());
        let effective_fee_bps = get_effective_fee_bps(&env, base_fee_bps, sender_volume);
        let platform_fee = calculate_fee(record.amount, effective_fee_bps);
        let driver_amount = record.amount.saturating_sub(platform_fee);

        let sender_volume_key = DataKey::SenderVolume(record.sender.clone());
        env.storage()
            .persistent()
            .set(&sender_volume_key, &sender_volume.saturating_add(1));
        // Issue #460: extend the volume entry's TTL so an active sender's
        // accrued tier discount cannot silently expire.
        env.storage().persistent().extend_ttl(
            &sender_volume_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Effects (state) are committed before the interaction (transfer)
        // below, per checks-effects-interactions.
        record.status = EscrowStatus::Released;
        save_escrow(&env, delivery_id, &record);
        // Issue #828: the escrow has left `Holdback`; drop its snapshotted
        // recovery deadline.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));

        let total_locked_key = DataKey::TotalLocked(record.token.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);
        env.storage().persistent().set(
            &total_locked_key,
            &current_total.saturating_sub(record.amount),
        );

        let fleet_management = get_fleet_management_contract(&env);
        settle_escrow_funds(
            &env,
            delivery_id,
            &record,
            fleet_management,
            driver_amount,
            platform_fee,
        );

        env.events().publish(
            (events::escrow_released(&env),),
            shared_types::EscrowReleasedEvent {
                delivery_id,
                driver: record.driver,
                amount: driver_amount,
                platform_fee,
            },
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn refund_escrow(env: Env, caller: Address, delivery_id: u64) {
        caller.require_auth();
        require_not_paused(&env);
        let mut record = load_escrow(&env, delivery_id);
        let admin_authorized = is_admin(&env, &caller);
        let sender_authorized = caller == record.sender;
        // Two states are past the point where the sender may unilaterally
        // reclaim the funds, so both are admin-only refunds:
        //
        // - `Paused`: the escrow is under active dispute. Letting the sender
        //   self-refund here would bypass dispute resolution entirely and let
        //   them race the outcome the admin/dispute_resolution_contract is
        //   meant to decide (Issue #93).
        // - `Holdback`: the recipient has already confirmed delivery (this is
        //   the only transition into `Holdback`, via `mark_holdback_escrow`),
        //   so the driver has performed and the funds are earmarked for them
        //   pending `release_holdback_escrow`. A sender self-refund here would
        //   let them take back the full amount after the goods were delivered
        //   and after the driver was credited reputation for the delivery,
        //   leaving the driver unpaid. Clawing an escrow back after delivery
        //   confirmation is an arbitration outcome, not a sender privilege.
        //
        // In both cases an admin may still refund, so the protocol keeps its
        // recovery path; only the unilateral sender path is closed.
        if record.status == EscrowStatus::Paused || record.status == EscrowStatus::Holdback {
            if !admin_authorized {
                panic_with_error!(&env, FaniLabError::Unauthorized);
            }
        } else if !admin_authorized && !sender_authorized {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        // Issue #372 (SECURITY): Block sender-initiated refund when the delivery
        // is already `InTransit`.
        //
        // The delivery_contract state machine correctly rejects sender cancellation
        // from `InTransit`, but `refund_escrow` previously only checked the
        // *escrow* state (still `Locked`) and the sender's identity, allowing the
        // sender to bypass the stricter delivery-contract restriction by calling the
        // escrow contract directly.  This leaves the driver unpaid after they have
        // taken custody of the goods and the cross-contract state inconsistent
        // (Delivery: InTransit, Escrow: Refunded).
        //
        // The fix: when the delivery contract is configured and the caller is the
        // sender (not the admin — admins retain the recovery path), cross-call the
        // delivery contract to read the current delivery state.  If the delivery is
        // `InTransit` (or any later non-cancellable state), the sender's refund
        // request is rejected with `Unauthorized`.  When the delivery contract is
        // not configured the check is skipped so existing deployments and tests that
        // do not wire up the delivery contract continue to work unchanged.
        if sender_authorized && !admin_authorized && record.status == EscrowStatus::Locked {
            if let Some(delivery_addr) = get_delivery_contract(&env) {
                let delivery: DeliveryRecord = env.invoke_contract(
                    &delivery_addr,
                    &Symbol::new(&env, "get_delivery"),
                    soroban_sdk::vec![&env, shared_types::DeliveryId::from(delivery_id).into_val(&env)],
                );
                match delivery.status {
                    // These states mean the driver is already in custody of the
                    // goods — sender may not self-refund from any of them.
                    DeliveryStatus::InTransit
                    | DeliveryStatus::Delivered
                    | DeliveryStatus::Disputed => {
                        panic_with_error!(&env, FaniLabError::Unauthorized);
                    }
                    // Pending / Active / Cancelled — sender refund is still
                    // permissible; fall through to the rest of the function.
                    _ => {}
                }
            }
        }
        if record.status != EscrowStatus::Locked
            && record.status != EscrowStatus::Paused
            && record.status != EscrowStatus::Holdback
        {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        // Issue #828: a refunded escrow leaves `Holdback`, so its snapshotted
        // recovery deadline is no longer meaningful.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));
        // Balance verification guard: confirm contract holds sufficient funds before transfer
        let contract_balance =
            token::Client::new(&env, &record.token).balance(&env.current_contract_address());
        if contract_balance < record.amount {
            panic_with_error!(&env, FaniLabError::InsufficientFunds);
        }

        // Issue #468: no reputation adjustment is performed here. Refunding a
        // `Holdback` escrow does mean reversing the reputation the driver was
        // credited at `confirm_delivery`, but this contract is not on the
        // `identity_reputation_contract` `AuthorizedContract` allowlist (only
        // the delivery and dispute contracts are), so calling
        // `decrease_reputation` from here reverted with `Unauthorized` and made
        // every Holdback refund — and with it the escrow's funds — permanently
        // unresolvable.
        //
        // Reputation adjustments now live exclusively in the
        // `dispute_resolution_contract`, which is on the allowlist: the
        // arbitration path (`raise_dispute` -> `resolve_dispute_refund_sender`)
        // applies the penalty before settling the escrow, and the escrow is
        // already `Paused` there, so this branch is not reached. A direct admin
        // refund out of `Holdback` is the protocol's recovery hatch and settles
        // the funds without touching reputation, exactly as this contract has
        // always done for every other refund path.
        //
        // Delegating the call to the dispute contract instead is not an option
        // either: the identity contract's pause guard re-enters this contract
        // (`is_paused`), and Soroban forbids re-entering a contract that is
        // already on the call stack.

        // Effects (state) are committed before the interaction (transfer)
        // below, per checks-effects-interactions.
        record.status = EscrowStatus::Refunded;
        save_escrow(&env, delivery_id, &record);
        // Issue #828: the escrow has left `Holdback`; drop its snapshotted
        // recovery deadline.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));

        let total_locked_key = DataKey::TotalLocked(record.token.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);
        env.storage().persistent().set(
            &total_locked_key,
            &current_total.saturating_sub(record.amount),
        );

        token::Client::new(&env, &record.token).transfer(
            &env.current_contract_address(),
            &record.sender,
            &record.amount,
        );

        env.events().publish(
            (events::escrow_refunded(&env),),
            shared_types::EscrowRefundedEvent {
                delivery_id,
                sender: record.sender,
                amount: record.amount,
            },
        );
    }

    /// Moves an escrow into `EscrowStatus::Paused` on behalf of the dispute
    /// state machine.
    ///
    /// **Authorization:** the configured `dispute_resolution_contract` only
    /// (Issue #445) — the same gate `freeze_funds` already uses. Previously the
    /// sender, recipient, or driver could call this directly, which paused the
    /// escrow without ever creating a `DisputeCase`. The funds were then
    /// unrecoverable: `resolve_dispute` / `resolve_dispute_split` require
    /// `Paused` state but are only reachable through a dispute case, so nothing
    /// could move the funds again. Disputes must therefore be raised through
    /// `dispute_resolution_contract::raise_dispute`, which records the case
    /// before freezing funds.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn raise_dispute(env: Env, caller: Address, delivery_id: u64) {
        caller.require_auth();
        require_not_paused(&env);
        let dispute_contract: Address = env
            .storage()
            .instance()
            .get(&DataKey::DisputeResolutionContract)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if caller != dispute_contract {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let mut record = load_escrow(&env, delivery_id);
        // Accept both Locked (pre-delivery dispute) and Holdback (post-delivery
        // dispute, after recipient has confirmed but before escrow is released).
        // This unblocks the Delivered → Disputed transition described in issue
        // #193: after confirm_delivery the escrow is in Holdback, not Locked,
        // so rejecting Holdback here made post-delivery disputes unreachable.
        // freeze_funds already treats Locked and Holdback identically, which
        // establishes the precedent that the transition is sound.  Terminal
        // states (Released, Refunded, Split) are still rejected.
        if record.status != EscrowStatus::Locked && record.status != EscrowStatus::Holdback {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        let timestamp = env.ledger().timestamp();
        record.status = EscrowStatus::Paused;
        record.disputed_by = Some(caller.clone());
        record.disputed_at = Some(timestamp);
        save_escrow(&env, delivery_id, &record);
        // Issue #828: the escrow is no longer in `Holdback`; drop its
        // snapshotted recovery deadline.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));
        env.events().publish(
            (events::delivery_disputed(&env),),
            shared_types::DeliveryDisputedEvent {
                delivery_id,
                reporter: caller,
                timestamp,
            },
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn resolve_dispute(env: Env, caller: Address, delivery_id: u64, release_to_driver: bool) {
        require_not_paused(&env);
        let mut record = load_escrow(&env, delivery_id);
        require_dispute_resolution_caller(&env, &caller, record.amount);
        if record.status != EscrowStatus::Paused {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }

        // Balance verification guard: confirm contract holds sufficient funds
        // before any state mutation or transfer.  Runs for both branches so
        // that a shortfall produces the typed InsufficientFunds error in all
        // cases rather than an opaque token-level failure deep inside
        // settle_escrow_funds (release branch) or the token transfer (refund
        // branch).  Matches the pattern used by release_escrow,
        // refund_escrow, release_holdback_escrow, resolve_dispute_split, and
        // reclaim_expired_escrow.  See issue #194.
        let contract_balance =
            token::Client::new(&env, &record.token).balance(&env.current_contract_address());
        if contract_balance < record.amount {
            panic_with_error!(&env, FaniLabError::InsufficientFunds);
        }

        // Checks + effects (state) are resolved per-branch first; the actual
        // fund transfer (interaction) happens only after all state below is
        // committed, per checks-effects-interactions. The release branch
        // computes the volume-discounted effective fee here — before the
        // sender-volume increment — so the amounts that move on-chain match
        // (Issue #190).
        let settle_params: Option<(Option<Address>, i128, i128)> = if release_to_driver {
            let base_fee_bps: u32 = env
                .storage()
                .instance()
                .get::<_, ProtocolConfig>(&StorageKey::ProtocolConfig)
                .map(|config| config.platform_fee_bps)
                .unwrap_or(0);
            let sender_volume = Self::get_sender_volume(env.clone(), record.sender.clone());
            let effective_fee_bps = get_effective_fee_bps(&env, base_fee_bps, sender_volume);
            let platform_fee = calculate_fee(record.amount, effective_fee_bps);
            let driver_amount = record.amount.saturating_sub(platform_fee);

            let sender_volume_key = DataKey::SenderVolume(record.sender.clone());
            env.storage()
                .persistent()
                .set(&sender_volume_key, &sender_volume.saturating_add(1));
            // Issue #460: extend the volume entry's TTL so an active sender's
            // accrued tier discount cannot silently expire.
            env.storage().persistent().extend_ttl(
                &sender_volume_key,
                ttl::LEDGER_TTL_THRESHOLD,
                ttl::LEDGER_TTL_EXTEND_TO,
            );

            record.status = EscrowStatus::Released;
            Some((
                get_fleet_management_contract(&env),
                driver_amount,
                platform_fee,
            ))
        } else {
            record.status = EscrowStatus::Refunded;
            None
        };

        save_escrow(&env, delivery_id, &record);
        // Issue #828: the escrow has left `Holdback`; drop its snapshotted
        // recovery deadline.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));

        let total_locked_key = DataKey::TotalLocked(record.token.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);
        env.storage().persistent().set(
            &total_locked_key,
            &current_total.saturating_sub(record.amount),
        );

        if let Some((fleet_management, driver_amount, platform_fee)) = settle_params {
            settle_escrow_funds(
                &env,
                delivery_id,
                &record,
                fleet_management,
                driver_amount,
                platform_fee,
            );
        } else {
            token::Client::new(&env, &record.token).transfer(
                &env.current_contract_address(),
                &record.sender,
                &record.amount,
            );
        }

        env.events().publish(
            (events::dispute_resolved(&env),),
            shared_types::DisputeResolvedEvent {
                delivery_id,
                resolver: caller,
            },
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn resolve_dispute_split(
        env: Env,
        caller: Address,
        delivery_id: u64,
        sender_share_bps: u32,
    ) {
        require_not_paused(&env);
        let mut record = load_escrow(&env, delivery_id);
        // When dispute resolution is configured, only that contract may invoke
        // this entry point for high-value escrows. It enforces mediator
        // approvals; allowing direct admin calls would bypass the threshold.
        require_dispute_resolution_caller(&env, &caller, record.amount);
        if sender_share_bps > 10000 {
            panic_with_error!(&env, EscrowError::InvalidFee);
        }
        if record.status != EscrowStatus::Paused {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        let contract_balance =
            token::Client::new(&env, &record.token).balance(&env.current_contract_address());
        if contract_balance < record.amount {
            panic_with_error!(&env, FaniLabError::InsufficientFunds);
        }

        let sender_amount = record.amount.saturating_mul(sender_share_bps as i128) / 10000;
        let driver_share_amount = record.amount.saturating_sub(sender_amount);

        let base_fee_bps: u32 = env
            .storage()
            .instance()
            .get::<_, ProtocolConfig>(&StorageKey::ProtocolConfig)
            .map(|config| config.platform_fee_bps)
            .unwrap_or(0);
        let sender_volume = Self::get_sender_volume(env.clone(), record.sender.clone());
        let effective_fee_bps = get_effective_fee_bps(&env, base_fee_bps, sender_volume);
        let platform_fee = calculate_fee(driver_share_amount, effective_fee_bps);
        let net_driver_amount = driver_share_amount.saturating_sub(platform_fee);

        let sender_volume_key = DataKey::SenderVolume(record.sender.clone());
        env.storage()
            .persistent()
            .set(&sender_volume_key, &sender_volume.saturating_add(1));
        // Issue #460: extend the volume entry's TTL so an active sender's
        // accrued tier discount cannot silently expire.
        env.storage().persistent().extend_ttl(
            &sender_volume_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Effects (state) are committed before the interactions (transfers)
        // below, per checks-effects-interactions.
        record.status = EscrowStatus::Split;
        save_escrow(&env, delivery_id, &record);
        // Issue #828: the escrow has left `Holdback`; drop its snapshotted
        // recovery deadline.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));

        let total_locked_key = DataKey::TotalLocked(record.token.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);
        env.storage().persistent().set(
            &total_locked_key,
            &current_total.saturating_sub(record.amount),
        );

        if sender_amount > 0 {
            token::Client::new(&env, &record.token).transfer(
                &env.current_contract_address(),
                &record.sender,
                &sender_amount,
            );
        }
        if net_driver_amount > 0 {
            let fleet_management = get_fleet_management_contract(&env);
            payout_driver(
                &env,
                &record.token,
                &record.driver,
                net_driver_amount,
                fleet_management.as_ref(),
                record.fleet_id,
                env.storage()
                    .persistent()
                    .get(&DataKey::EscrowPayoutAddress(delivery_id)),
            );
        }
        if platform_fee > 0 {
            let admin: Address = env
                .storage()
                .instance()
                .get(&StorageKey::Admin)
                .expect("Not initialized");
            token::Client::new(&env, &record.token).transfer(
                &env.current_contract_address(),
                &admin,
                &platform_fee,
            );
        }

        env.events().publish(
            (events::dispute_resolved(&env),),
            shared_types::DisputeResolvedEvent {
                delivery_id,
                resolver: caller,
            },
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn release_holdback_escrow(env: Env, caller: Address, delivery_id: u64) {
        caller.require_auth();
        require_not_paused(&env);
        let record = load_escrow(&env, delivery_id);
        let admin_authorized = is_admin(&env, &caller);
        let recipient_authorized = caller == record.recipient;
        if !admin_authorized && !recipient_authorized {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        if record.status != EscrowStatus::Holdback {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        let driver = record.driver.clone();
        let (driver_amount, platform_fee) = settle_holdback_escrow(&env, delivery_id, record);

        env.events().publish(
            (events::escrow_released(&env), delivery_id),
            (driver, driver_amount, platform_fee),
        );
    }

    /// Permissionless counterpart to `release_holdback_escrow`: once an
    /// escrow has sat in `Holdback` for at least `get_holdback_window()`
    /// seconds since `mark_holdback_escrow` set `holdback_started_at`,
    /// *anyone* may call this to settle it to the driver. Without this, a
    /// recipient who never calls `release_holdback_escrow` (and no dispute is
    /// raised to freeze the escrow) could strand the driver's funds in
    /// `Holdback` indefinitely, since the only other exits require the
    /// recipient or an admin to act (Issue #192).
    ///
    /// A `Paused` escrow — including one frozen out of `Holdback` via
    /// `freeze_funds` — is unaffected: this only ever accepts `Holdback`, so
    /// once an escrow is frozen it falls back to admin arbitration exactly
    /// as before.
    ///
    /// Issue #828: the deadline is the one snapshotted when the escrow entered
    /// `Holdback` (`DataKey::HoldbackDeadline`), not a recomputation from the
    /// live `HoldbackWindow` setting. Changing the window afterwards therefore
    /// applies only to escrows that enter `Holdback` later. For records that
    /// entered `Holdback` before the snapshot key existed, the deadline is
    /// derived once from `holdback_started_at` + the current window and
    /// persisted, preserving storage compatibility without a migration.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn release_expired_holdback(env: Env, delivery_id: u64) {
        require_not_paused(&env);
        let record = load_escrow(&env, delivery_id);
        if record.status != EscrowStatus::Holdback {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        let deadline_key = DataKey::HoldbackDeadline(delivery_id);
        let deadline: u64 = match env.storage().persistent().get(&deadline_key) {
            Some(deadline) => deadline,
            None => {
                // Legacy record: no deadline was snapshotted on entry. Derive
                // it from the entry timestamp and the current window, then
                // persist it so subsequent reads are stable.
                let holdback_started_at = record
                    .holdback_started_at
                    .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::InvalidState));
                let derived = holdback_started_at.saturating_add(get_holdback_window(&env));
                env.storage().persistent().set(&deadline_key, &derived);
                env.storage().persistent().extend_ttl(
                    &deadline_key,
                    ttl::LEDGER_TTL_THRESHOLD,
                    ttl::LEDGER_TTL_EXTEND_TO,
                );
                derived
            }
        };
        if env.ledger().timestamp() < deadline {
            panic_with_error!(&env, FaniLabError::TimelockNotElapsed);
        }
        let driver = record.driver.clone();
        let (driver_amount, platform_fee) = settle_holdback_escrow(&env, delivery_id, record);

        env.events().publish(
            (Symbol::new(&env, "holdback_expired_released"), delivery_id),
            (driver, driver_amount, platform_fee),
        );
    }

    /// Update the holdback window used for escrows that enter `Holdback` from
    /// now on. Escrows already waiting in `Holdback` keep the deadline
    /// snapshotted at entry (Issue #828), so shortening or extending this
    /// setting never retroactively changes their recovery time.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_holdback_window(env: Env, admin: Address, new_window_seconds: u64) {
        admin.require_auth();
        require_admin(&env, &admin);
        if new_window_seconds < constants::MIN_HOLDBACK_WINDOW_SECONDS
            || new_window_seconds > constants::MAX_HOLDBACK_WINDOW_SECONDS
        {
            panic_with_error!(&env, EscrowError::InvalidState);
        }
        env.storage()
            .instance()
            .set(&DataKey::HoldbackWindow, &new_window_seconds);
        extend_instance_ttl(&env);
        env.events().publish(
            (Symbol::new(&env, "holdback_window_updated"),),
            (admin, new_window_seconds),
        );
    }

    /// Current holdback window (in seconds), falling back to
    /// `DEFAULT_HOLDBACK_WINDOW_SECONDS` when the admin has never set one.
    pub fn get_holdback_window(env: Env) -> u64 {
        get_holdback_window(&env)
    }

    /// Recovery deadline (ledger timestamp) snapshotted for an escrow in
    /// `Holdback`, or `None` if the escrow is not in `Holdback` / has no
    /// stored deadline yet (Issue #828).
    pub fn get_holdback_deadline(env: Env, delivery_id: u64) -> Option<u64> {
        env.storage()
            .persistent()
            .get(&DataKey::HoldbackDeadline(delivery_id))
    }

    /// Returns `true` if an escrow record exists for the given `delivery_id`.
    ///
    /// Used by `delivery_contract::get_combined_state` to determine whether the
    /// escrow has been created yet before attempting to fetch it, avoiding a
    /// panic for freshly created, unfunded deliveries (Issue #395).
    pub fn has_escrow(env: Env, delivery_id: u64) -> bool {
        env.storage().persistent().has(&escrow_key(delivery_id))
    }

    pub fn get_escrow(env: Env, delivery_id: u64) -> EscrowRecord {
        let key = escrow_key(delivery_id);
        env.storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(env, FaniLabError::DeliveryNotFound))
    }

    /// Dispute-contract entry point for freezing an escrow's funds.
    ///
    /// Intentionally NOT gated on `require_not_paused`: this only moves an
    /// escrow into the Paused (disputed) state and never transfers funds, so it
    /// remains available during a protocol pause. The caller is restricted to
    /// the configured `dispute_resolution_contract` below. Because that
    /// contract's `raise_dispute` only admits the sender / recipient / driver,
    /// this path is *not* reachable by an administrator — see
    /// `admin_freeze_funds`, which is the admin-facing counterpart (Issue #461).
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn freeze_funds(env: Env, caller: Address, delivery_id: u64) {
        caller.require_auth();
        let dispute_contract = env
            .storage()
            .instance()
            .get(&DataKey::DisputeResolutionContract)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));
        if caller != dispute_contract {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        apply_freeze_funds(&env, &caller, delivery_id);
    }

    /// Admin-only counterpart to `freeze_funds` (Issue #461).
    ///
    /// `freeze_funds` documents that an admin should be able to secure a
    /// suspicious escrow while the protocol is paused for an incident, but its
    /// only caller is `dispute_resolution_contract`, whose `raise_dispute`
    /// rejects admin callers — so the documented admin path was unreachable.
    /// This entry point makes it real: callable only by the protocol admin, not
    /// gated on `require_not_paused`, and it moves the escrow into the same
    /// Paused (disputed) state as `freeze_funds` without ever transferring
    /// funds.
    pub fn admin_freeze_funds(env: Env, admin: Address, delivery_id: u64) {
        admin.require_auth();
        require_admin(&env, &admin);
        // Intentionally NOT gated on require_not_paused — see above.
        apply_freeze_funds(&env, &admin, delivery_id);
        if let Some(delivery_contract) = get_delivery_contract(&env) {
            let _: () = env.invoke_contract(
                &delivery_contract,
                &Symbol::new(&env, "sync_dispute_from_escrow"),
                soroban_sdk::vec![
                    &env,
                    env.current_contract_address().into_val(&env),
                    admin.into_val(&env),
                    shared_types::DeliveryId::from(delivery_id).into_val(&env),
                ],
            );
        }
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn reclaim_expired_escrow(env: Env, delivery_id: u64) {
        require_not_paused(&env);
        let mut record = load_escrow(&env, delivery_id);
        if record.status != EscrowStatus::Locked {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        if let Some(expires_at) = record.expires_at {
            let current_timestamp = env.ledger().timestamp();
            if current_timestamp <= expires_at {
                panic_with_error!(&env, FaniLabError::InvalidState);
            }
        } else {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }
        let contract_balance =
            token::Client::new(&env, &record.token).balance(&env.current_contract_address());

        let total_locked_key = DataKey::TotalLocked(record.token.clone());
        let current_total: i128 = env
            .storage()
            .persistent()
            .get(&total_locked_key)
            .unwrap_or(0);

        if contract_balance < record.amount || current_total > contract_balance {
            panic_with_error!(&env, FaniLabError::InsufficientFunds);
        }
        // Effects (state) are committed before the interaction (transfer)
        // below, per checks-effects-interactions.
        record.status = EscrowStatus::Refunded;
        save_escrow(&env, delivery_id, &record);
        // Issue #828: the escrow has left `Holdback`; drop its snapshotted
        // recovery deadline.
        env.storage()
            .persistent()
            .remove(&DataKey::HoldbackDeadline(delivery_id));
        env.storage().persistent().set(
            &total_locked_key,
            &current_total.saturating_sub(record.amount),
        );

        token::Client::new(&env, &record.token).transfer(
            &env.current_contract_address(),
            &record.sender,
            &record.amount,
        );

        env.events().publish(
            (events::escrow_refunded(&env),),
            shared_types::EscrowRefundedEvent {
                delivery_id,
                sender: record.sender,
                amount: record.amount,
            },
        );
    }

    /// Get all escrow delivery IDs for a sender.
    pub fn get_escrows_by_sender(env: Env, sender: Address) -> soroban_sdk::Vec<u64> {
        index_page(&env, sender, 0, 0, 100)
    }

    /// Get all escrow delivery IDs for a recipient.
    pub fn get_escrows_by_recipient(env: Env, recipient: Address) -> soroban_sdk::Vec<u64> {
        index_page(&env, recipient, 1, 0, 100)
    }

    /// Get all escrow delivery IDs for a driver.
    pub fn get_escrows_by_driver(env: Env, driver: Address) -> soroban_sdk::Vec<u64> {
        index_page(&env, driver, 2, 0, 100)
    }

    #[rustfmt::skip]
    pub fn get_escrows_page(env: Env, owner: Address, kind: u32, offset: u32, limit: u32) -> soroban_sdk::Vec<u64> {
        index_page(&env, owner, kind, offset, limit)
    }

    pub fn get_total_locked(env: Env, token: Address) -> i128 {
        let key = DataKey::TotalLocked(token);
        env.storage().persistent().get(&key).unwrap_or(0)
    }

    /// Returns the amount of untracked balance for a given token without executing
    /// a sweep. This is a read-only view function used for visibility and monitoring.
    ///
    /// Untracked balance = contract_balance - total_locked. If the contract balance
    /// is less than or equal to total_locked, returns 0 (indicating nothing to sweep).
    ///
    /// This allows operators to:
    /// 1. Verify the sweep amount before executing sweep_untracked_balance
    /// 2. Monitor untracked balance as a key metric
    /// 3. Detect misclassified funds (issue #188)
    pub fn get_untracked_balance(env: Env, token: Address) -> i128 {
        let contract_balance =
            token::Client::new(&env, &token).balance(&env.current_contract_address());
        let total_locked = Self::get_total_locked(env, token);
        contract_balance.saturating_sub(total_locked)
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn sweep_untracked_balance(
        env: Env,
        admin: Address,
        token: Address,
        recipient: Address,
    ) -> i128 {
        admin.require_auth();
        require_admin(&env, &admin);
        extend_instance_ttl(&env);

        if recipient == env.current_contract_address() {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }

        let contract_balance =
            token::Client::new(&env, &token).balance(&env.current_contract_address());
        let total_locked = Self::get_total_locked(env.clone(), token.clone());

        if contract_balance <= total_locked {
            return 0;
        }

        let untracked_balance = contract_balance.saturating_sub(total_locked);
        token::Client::new(&env, &token).transfer(
            &env.current_contract_address(),
            &recipient,
            &untracked_balance,
        );

        env.events().publish(
            (Symbol::new(&env, "untracked_balance_swept"),),
            (token.clone(), untracked_balance, recipient),
        );

        untracked_balance
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_volume_tiers(env: Env, admin: Address, tiers: soroban_sdk::Vec<VolumeTier>) {
        admin.require_auth();
        require_admin(&env, &admin);
        validate_volume_tiers(&env, &tiers);

        env.storage()
            .persistent()
            .set(&DataKey::VolumeTiers, &tiers);
        env.storage().persistent().extend_ttl(
            &DataKey::VolumeTiers,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.events().publish(
            (Symbol::new(&env, "volume_tiers_updated"),),
            (admin, tiers.len()),
        );
    }

    pub fn get_volume_tiers(env: Env) -> soroban_sdk::Vec<VolumeTier> {
        env.storage()
            .persistent()
            .get(&DataKey::VolumeTiers)
            .unwrap_or_else(|| soroban_sdk::Vec::new(&env))
    }

    /// Return the sender's volume counter: the number of completed settlements
    /// for `sender` (Issue #840).
    ///
    /// The value is a `u32` **count of settlements**, not a token amount or a
    /// value total. It starts at `0` and is incremented by one on each
    /// successful settlement — `release_escrow`, the driver-release branch of
    /// `resolve_dispute`, `resolve_dispute_split`, `release_holdback_escrow`,
    /// and `release_expired_holdback`. Refund paths (`refund_escrow`,
    /// `reclaim_expired_escrow`, and the refund branch of `resolve_dispute`)
    /// leave it unchanged.
    ///
    /// Volume tiers (`set_volume_tiers`) compare their `volume_threshold`
    /// against this count. Because the counter is read *before* it is
    /// incremented for the settlement in progress, a threshold of `N` starts
    /// affecting fees on the settlement that begins with a count of `N` — i.e.
    /// the sender's `(N + 1)`th completed settlement. For example, with a tier
    /// `{ volume_threshold: 2, discount_bps: 100 }` and a 500 bps base fee, a
    /// sender with count `0` pays 500 bps on their first settlement (count
    /// becomes `1`), pays 500 bps on their second (count becomes `2`), and pays
    /// 400 bps on their third and later settlements.
    ///
    /// The escrow `amount` is independent of this counter: a single large
    /// escrow advances the count by exactly one, and the fee is computed from
    /// the escrow amount using the tier selected by the count.
    pub fn get_sender_volume(env: Env, sender: Address) -> u32 {
        let key = DataKey::SenderVolume(sender);
        env.storage().persistent().get(&key).unwrap_or(0)
    }
}

#[cfg(test)]
mod test;
