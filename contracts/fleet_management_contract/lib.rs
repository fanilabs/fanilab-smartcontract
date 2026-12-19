#![no_std]

use shared_types::{
    events, is_admin, ttl, DriverInvitedEvent, DriverProfile, DriverRemovedEvent,
    FleetDeactivatedEvent, FleetOwnerReassignedEvent, FleetReactivatedEvent, FleetRegisteredEvent,
    FleetTreasuryChangeProposedEvent, FleetTreasuryForceUpdatedEvent, FleetTreasuryUpdatedEvent,
    FaniLabError, InviteAcceptedEvent, PayoutRoutingFallbackEvent, StorageKey,
};
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, Address, Env, IntoVal,
    Symbol,
};

// ── Types ─────────────────────────────────────────────────────────────────────

/// Maximum number of drivers per fleet roster to prevent unbounded storage growth.
pub const MAX_ROSTER_SIZE: u32 = 10000;

/// Maximum number of roster entries a single `get_fleet_roster` call may read
/// (Issue #442).  `limit` is clamped to this value so one invocation can never
/// exceed Soroban's ledger read-entry budget on a large fleet; off-chain
/// callers page through the roster with `offset`.
pub const MAX_ROSTER_PAGE_SIZE: u32 = 100;

/// Maximum number of signers a fleet may configure (Issue #463).
///
/// `FleetProfile.signers` is stored as one vector that must be fully
/// deserialized on every signer-gated call. Soroban's strict CPU/memory
/// bounds mean an oversized vector would make loading the profile panic
/// permanently, bricking the fleet — including any admin override. The cap
/// keeps the stored vector safely within the deserialization budget while
/// leaving ample room for realistic multisig setups.
pub const MAX_SIGNERS_PER_FLEET: u32 = 20;

/// Maximum number of co-signers a caller may submit to a signer-gated call
/// (Issue #835).
///
/// `require_signer_threshold` iterates the submitted `co_signers` vector, so
/// an unbounded argument would let a caller force arbitrary amounts of work
/// (and authorization requests) with duplicates or nonmember addresses. The
/// bound is at least `MAX_SIGNERS_PER_FLEET` so every valid configured quorum
/// remains representable.
pub const MAX_CO_SIGNERS: u32 = MAX_SIGNERS_PER_FLEET;

/// Minimum delay between proposing a fleet treasury change and it becoming
/// eligible for confirmation, giving active drivers advance notice before
/// the treasury used for future escrow payout snapshots changes (Issue #70).
/// Already-created escrows keep the `EscrowPayoutAddress` recorded at creation
/// time and are not redirected by this change.
pub const TREASURY_CHANGE_TIMELOCK_SECONDS: u64 = 3 * 24 * 60 * 60; // 3 days
pub const PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS: u64 = 3 * 24 * 60 * 60; // 3 days

/// Validity window for a pending driver invitation (Issue #829).
///
/// A `Pending` invitation is only acceptable while the ledger timestamp is
/// strictly less than `invited_at + DRIVER_INVITE_VALIDITY_SECONDS`. Once
/// that deadline passes the invitation is expired: `accept_fleet_invite`
/// rejects it with `FleetError::InviteExpired` (leaving roster counts
/// untouched) and `add_driver_to_fleet` may issue a fresh invitation that
/// replaces the stale one. The deadline is inspectable via
/// `get_driver_invite_expiry`.
pub const DRIVER_INVITE_VALIDITY_SECONDS: u64 = 7 * 24 * 60 * 60; // 7 days

fn require_escrow_not_paused(env: &Env) {
    let Some(escrow_contract) = env
        .storage()
        .instance()
        .get::<_, Address>(&DataKey::EscrowContract)
    else {
        return;
    };
    let paused: bool = env.invoke_contract(
        &escrow_contract,
        &Symbol::new(env, "is_paused"),
        soroban_sdk::vec![env],
    );
    if paused {
        panic_with_error!(env, shared_types::FaniLabError::ProtocolPaused);
    }
}

/// Require that `driver` has a `DriverProfile` in the configured
/// identity_reputation_contract (Issue #451).
///
/// Without this check any address holding a `Pending` invite — including a
/// typo'd or throwaway one — could promote itself to `Active` and permanently
/// consume one of the fleet's O(n)-constrained roster slots
/// (`MAX_ROSTER_SIZE`). Because an unregistered address can never legally
/// complete a delivery (the reputation cross-contract call panics), the fleet
/// owner would have to pay gas to evict it later.
///
/// The check is skipped when no identity contract is configured, preserving
/// the pre-#451 behaviour for standalone deployments that do not run the
/// identity/reputation contract at all.
fn require_registered_driver(env: &Env, driver: &Address) {
    let Some(identity_addr) = env
        .storage()
        .instance()
        .get::<DataKey, Address>(&DataKey::IdentityContract)
    else {
        return;
    };
    let has_profile: bool = env.invoke_contract(
        &identity_addr,
        &Symbol::new(env, "has_driver_profile"),
        soroban_sdk::vec![env, driver.clone().into_val(env)],
    );
    if !has_profile {
        panic_with_error!(env, FleetError::DriverNotRegistered);
    }
}

/// Require that `caller` plus `co_signers` together include at least
/// `profile.signature_threshold` distinct addresses from the fleet's
/// configured signer list, with every counted co-signer having
/// independently authorized this transaction (`caller`'s own auth is the
/// caller's responsibility, checked before this function runs).
///
/// Previously this only ever checked `caller` alone, so a threshold of 2+
/// could never be satisfied by any single call and every fleet with
/// `signature_threshold > 1` was permanently locked out of every
/// signer-gated action. `co_signers` lets a caller submit the additional
/// authorizations a multi-sig fleet actually needs in one transaction.
/// Duplicates (whether `caller` repeated in `co_signers`, or the same
/// address repeated within `co_signers`) are only counted once. A signer
/// who is not in `profile.signers` contributes nothing to the count.
fn require_signer_threshold(
    env: &Env,
    profile: &FleetProfile,
    caller: &Address,
    co_signers: &soroban_sdk::Vec<Address>,
) {
    // Issue #835: bound the submitted co-signer list before iterating it or
    // requesting any authorization, so duplicates and nonmember addresses
    // cannot drive unbounded work.
    if co_signers.len() > MAX_CO_SIGNERS {
        panic_with_error!(env, FleetError::InvalidConfiguration);
    }

    let mut counted: soroban_sdk::Vec<Address> = soroban_sdk::Vec::new(env);
    let mut authorized_signer_count = 0u32;

    if profile.signers.contains(caller) {
        authorized_signer_count += 1;
        counted.push_back(caller.clone());
    }

    for i in 0..co_signers.len() {
        if let Some(signer) = co_signers.get(i) {
            if counted.contains(&signer) {
                continue;
            }
            if profile.signers.contains(&signer) {
                signer.require_auth();
                authorized_signer_count += 1;
                counted.push_back(signer);
            }
        }
    }

    if authorized_signer_count < profile.signature_threshold {
        panic_with_error!(env, FaniLabError::Unauthorized);
    }
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum FleetError {
    FleetNotFound = 4,
    DriverAlreadyInvited = 5,
    InviteNotFound = 6,
    DriverAlreadyActive = 7,
    NoPendingTreasuryChange = 8,
    FleetInactive = 10,
    InvalidConfiguration = 11,
    /// Roster compaction read a slot that was expected to exist but was absent
    /// from persistent storage — indicates corrupted or out-of-sync state.
    InternalStorageError = 12,
    /// The accepting address has no `DriverProfile` in the configured
    /// identity_reputation_contract, so it cannot legally complete a
    /// delivery (Issue #451).
    DriverNotRegistered = 13,
    /// The fleet already holds `MAX_ROSTER_SIZE` active drivers.
    RosterFull = 14,
    NoPendingContractChange = 15,
    ContractChangeTimelockNotElapsed = 16,
    NoPendingOwnerReassignment = 17,
    /// The pending driver invitation has passed its expiry deadline
    /// (Issue #829). The driver must be re-invited.
    InviteExpired = 18,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DriverFleetStatus {
    /// Driver has been invited but has not yet accepted.
    Pending,
    /// Driver has accepted and is an active member of the fleet.
    Active,
    /// Driver has been removed from the fleet (terminal state, historical record preserved).
    Removed,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetProfile {
    pub fleet_id: u64,
    pub owner: Address,
    pub treasury: Address,
    pub total_active_drivers: u32,
    pub signers: soroban_sdk::Vec<Address>,
    pub signature_threshold: u32,
    /// Whether the fleet is currently operating. Set to `false` by
    /// `deactivate_fleet` (Issue #108); a deactivated fleet rejects new
    /// driver invitations and is not selected for new driver payouts. Payout
    /// destinations for existing escrows are fixed when those escrows are
    /// created.
    pub active: bool,
}

/// A treasury change proposed by the fleet owner but not yet confirmed.
/// Becomes eligible for confirmation once `activates_at` has elapsed.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingTreasuryChange {
    pub treasury: Address,
    pub activates_at: u64,
}

/// Persistent storage keys for the fleet management contract.
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Instance key — optional address of the identity_reputation_contract.
    IdentityContract,
    /// Instance key — address of the escrow contract used for pause checks.
    EscrowContract,
    /// Persistent key — monotonically incrementing fleet counter.
    FleetCounter,
    /// Persistent key — fleet profile keyed by fleet id.
    Fleet(u64),
    /// Persistent key — driver's status within a fleet (Pending | Active).
    DriverFleet(u64, Address),
    /// Persistent key — expiry metadata for a pending driver invitation
    /// (Issue #829).
    DriverInviteExpiry(u64, Address),
    /// Persistent key — one active roster entry, keyed by fleet and index.
    FleetRoster(u64, u32),
    /// Persistent key — monotonically incrementing roster generation for a
    /// fleet. Bumped on every membership mutation so paged roster reads can
    /// detect that the roster changed between pages (Issue #836).
    RosterGeneration(u64),
    /// Persistent key — pending, not-yet-confirmed treasury change for a fleet.
    PendingTreasury(u64),
    /// Persistent key — pending admin-proposed owner reassignment for a fleet.
    PendingFleetOwnerReassignment(u64),
    /// Instance key — pending identity contract address awaiting confirmation.
    PendingIdentityContract,
    /// Instance key — pending escrow contract address awaiting confirmation.
    PendingEscrowContract,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingContractAddress {
    pub address: Address,
    pub proposed_by: Address,
    pub activates_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingFleetOwnerReassignment {
    pub new_owner: Address,
    pub admin: Address,
}

/// Expiry metadata for a pending driver invitation (Issue #829).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingDriverInvite {
    pub invited_at: u64,
    pub expires_at: u64,
}

/// One page of a fleet's active driver roster, tagged with the roster
/// generation it was read at (Issue #836).
///
/// Clients paging through the roster MUST compare `generation` across pages
/// and restart enumeration from `offset = 0` when it changes, because
/// membership mutations (notably driver removal, which swaps the last member
/// into the vacated slot) can otherwise cause drivers to be missed or
/// repeated.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RosterPage {
    pub generation: u64,
    pub drivers: soroban_sdk::Vec<Address>,
}

fn get_roster_generation_value(env: &Env, fleet_id: u64) -> u64 {
    env.storage()
        .persistent()
        .get(&DataKey::RosterGeneration(fleet_id))
        .unwrap_or(0u64)
}

fn bump_roster_generation(env: &Env, fleet_id: u64) {
    let key = DataKey::RosterGeneration(fleet_id);
    let next = get_roster_generation_value(env, fleet_id).saturating_add(1);
    env.storage().persistent().set(&key, &next);
    env.storage().persistent().extend_ttl(
        &key,
        ttl::LEDGER_TTL_THRESHOLD,
        ttl::LEDGER_TTL_EXTEND_TO,
    );
}

// ── Contract ──────────────────────────────────────────────────────────────────

#[contract]
pub struct FleetManagementContract;

#[contractimpl]
impl FleetManagementContract {
    // ── Initialisation ────────────────────────────────────────────────────────

    /// Initialise the contract, setting the admin and zeroing the fleet counter.
    pub fn init(env: Env, admin: Address) {
        if env.storage().instance().has(&StorageKey::Admin) {
            panic_with_error!(&env, FaniLabError::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&StorageKey::Admin, &admin);
        env.storage()
            .persistent()
            .set(&DataKey::FleetCounter, &0u64);
    }

    /// Propose an identity_reputation_contract address. The address takes
    /// effect only after the three-day review period and a separate confirmation.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_identity_contract(env: Env, admin: Address, identity_contract: Address) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let activates_at = env
            .ledger()
            .timestamp()
            .saturating_add(PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS);
        env.storage().instance().set(
            &DataKey::PendingIdentityContract,
            &PendingContractAddress {
                address: identity_contract.clone(),
                proposed_by: admin.clone(),
                activates_at,
            },
        );
        env.storage()
            .instance()
            .extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        env.events().publish(
            (Symbol::new(&env, "identity_contract_change_proposed"),),
            (admin, identity_contract, activates_at),
        );
    }

    pub fn confirm_identity_contract(env: Env) {
        let pending: PendingContractAddress = env
            .storage()
            .instance()
            .get(&DataKey::PendingIdentityContract)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::NoPendingContractChange));
        if env.ledger().timestamp() < pending.activates_at {
            panic_with_error!(&env, FleetError::ContractChangeTimelockNotElapsed);
        }
        env.storage()
            .instance()
            .set(&DataKey::IdentityContract, &pending.address);
        env.storage()
            .instance()
            .remove(&DataKey::PendingIdentityContract);
        env.storage()
            .instance()
            .extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        env.events().publish(
            (Symbol::new(&env, "identity_contract_updated"),),
            (pending.proposed_by, pending.address),
        );
    }

    pub fn get_pending_identity_contract(env: Env) -> Option<PendingContractAddress> {
        env.storage()
            .instance()
            .get(&DataKey::PendingIdentityContract)
    }

    /// Return the configured identity_reputation_contract address, if any.
    pub fn get_identity_contract(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .get(&DataKey::IdentityContract)
    }

    /// Propose an escrow contract address. The address takes effect only
    /// after the three-day review period and a separate confirmation.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_escrow_contract(env: Env, admin: Address, escrow_contract: Address) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let activates_at = env
            .ledger()
            .timestamp()
            .saturating_add(PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS);
        env.storage().instance().set(
            &DataKey::PendingEscrowContract,
            &PendingContractAddress {
                address: escrow_contract.clone(),
                proposed_by: admin.clone(),
                activates_at,
            },
        );
        env.storage()
            .instance()
            .extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        env.events().publish(
            (Symbol::new(&env, "escrow_contract_change_proposed"),),
            (admin, escrow_contract, activates_at),
        );
    }

    pub fn confirm_escrow_contract(env: Env) {
        let pending: PendingContractAddress = env
            .storage()
            .instance()
            .get(&DataKey::PendingEscrowContract)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::NoPendingContractChange));
        if env.ledger().timestamp() < pending.activates_at {
            panic_with_error!(&env, FleetError::ContractChangeTimelockNotElapsed);
        }
        env.storage()
            .instance()
            .set(&DataKey::EscrowContract, &pending.address);
        env.storage()
            .instance()
            .remove(&DataKey::PendingEscrowContract);
        env.storage()
            .instance()
            .extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        env.events().publish(
            (Symbol::new(&env, "escrow_contract_updated"),),
            (pending.proposed_by, pending.address),
        );
    }

    pub fn get_pending_escrow_contract(env: Env) -> Option<PendingContractAddress> {
        env.storage()
            .instance()
            .get(&DataKey::PendingEscrowContract)
    }

    /// Return the configured escrow_contract address, if any.
    pub fn get_escrow_contract(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .get(&DataKey::EscrowContract)
    }

    // ── Issue #67 — register_fleet ────────────────────────────────────────────

    /// Register a new fleet, designating an owner and a treasury wallet.
    ///
    /// The caller (owner) must sign the transaction.  Returns the new fleet id.
    /// If an identity contract is configured, automatically creates an identity
    /// profile for the owner via a cross-contract call.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn register_fleet(env: Env, owner: Address, treasury: Address) -> u64 {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        owner.require_auth();
        require_escrow_not_paused(&env);
        if owner == treasury {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        // Bump and persist the fleet counter.
        let counter_key = DataKey::FleetCounter;
        let current: u64 = env
            .storage()
            .persistent()
            .get(&counter_key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized));

        let fleet_id: u64 = current + 1;
        env.storage().persistent().set(&counter_key, &fleet_id);

        // Build and store the fleet profile with single-owner multi-sig (backward compatible).
        let mut signers = soroban_sdk::Vec::new(&env);
        signers.push_back(owner.clone());

        let profile = FleetProfile {
            fleet_id,
            owner: owner.clone(),
            treasury: treasury.clone(),
            total_active_drivers: 0,
            signers,
            signature_threshold: 1u32,
            active: true,
        };

        let fleet_key = DataKey::Fleet(fleet_id);
        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Issue #73 — if identity contract is configured, register the fleet
        // owner as a driver in the identity_reputation_contract.
        //
        // `register_driver` is idempotent (it mirrors `register_user`): an
        // owner who is already a registered driver simply has their existing
        // profile returned unchanged, so the defensive `has_driver_profile`
        // pre-check that used to guard against an `AlreadyInitialized` panic
        // is no longer needed.
        if let Some(identity_addr) = env
            .storage()
            .instance()
            .get::<DataKey, Address>(&DataKey::IdentityContract)
        {
            let _: DriverProfile = env.invoke_contract(
                &identity_addr,
                &Symbol::new(&env, "register_driver"),
                soroban_sdk::vec![&env, owner.clone().into_val(&env)],
            );
        }

        // Emit event: topic = "fleet_registered", data = (fleet_id, owner, treasury).
        env.events().publish(
            (events::fleet_registered(&env),),
            FleetRegisteredEvent {
                fleet_id,
                owner,
                treasury,
            },
        );

        fleet_id
    }

    /// Return the stored profile for a fleet.  Panics with `FleetNotFound` when
    /// no fleet with that id exists.
    pub fn get_fleet(env: Env, fleet_id: u64) -> FleetProfile {
        env.storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound))
    }

    /// Return whether a fleet with `fleet_id` exists (Issue #837).
    ///
    /// This is a pure storage existence check: it requires no authorization
    /// and performs no state mutation.  Returns `true` for any stored fleet
    /// record — active or deactivated — and `false` for unknown ids.  Unlike
    /// `get_fleet`, it never panics, and unlike `get_fleet_roster` it lets
    /// callers distinguish an existing fleet with an empty roster from a
    /// nonexistent fleet.
    pub fn has_fleet(env: Env, fleet_id: u64) -> bool {
        env.storage().persistent().has(&DataKey::Fleet(fleet_id))
    }

    // ── Issue #108 — deactivate_fleet ─────────────────────────────────────────

    /// Deactivate a fleet, marking it inactive (terminal, closable lifecycle
    /// step). Callable by the fleet owner or the contract admin.
    ///
    /// Once deactivated, `add_driver_to_fleet` rejects new invitations and
    /// `get_payout_address` falls back to routing payouts to the driver's own
    /// address instead of the fleet treasury. Existing drivers are left in
    /// place rather than auto-removed; they may be individually removed via
    /// `remove_driver_from_fleet` if desired.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn deactivate_fleet(env: Env, caller: Address, fleet_id: u64) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        caller.require_auth();
        require_escrow_not_paused(&env);

        let fleet_key = DataKey::Fleet(fleet_id);
        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&fleet_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if profile.owner != caller && !is_admin(&env, &caller) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        profile.active = false;
        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::fleet_deactivated(&env),),
            FleetDeactivatedEvent { fleet_id, caller },
        );
    }

    // ── Issue #389 — reactivate_fleet ─────────────────────────────────────────

    /// Reactivate a fleet that was previously deactivated, restoring it to
    /// operational status.  This is the inverse of `deactivate_fleet`.
    ///
    /// Only the fleet owner or the contract admin may call this.  Panics with
    /// `FleetError::InvalidConfiguration` when the fleet is already active,
    /// mirroring `suspend_driver`/`reinstate_driver` semantics used in the
    /// identity_reputation_contract.
    ///
    /// Once reactivated, `add_driver_to_fleet` accepts new invitations again
    /// and `get_payout_address` resumes routing active-member payouts to the
    /// fleet treasury.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn reactivate_fleet(env: Env, caller: Address, fleet_id: u64) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        caller.require_auth();
        require_escrow_not_paused(&env);

        let fleet_key = DataKey::Fleet(fleet_id);
        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&fleet_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if profile.owner != caller && !is_admin(&env, &caller) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        // Guard: fleet must currently be inactive.
        if profile.active {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        profile.active = true;
        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::fleet_reactivated(&env),),
            FleetReactivatedEvent { fleet_id, caller },
        );
    }

    // ── Issue #69 — admin override / recovery ─────────────────────────────────

    /// Propose an owner reassignment without the current owner's cooperation.
    ///
    /// This is an emergency recovery path for when a fleet owner's key is
    /// lost or compromised. Only the contract admin may propose the change;
    /// the proposed owner must separately accept with their own authorization,
    /// preventing a typo from transferring control to an unusable address.
    ///
    /// Re-proposing replaces the pending target. The owner, signer set, and
    /// pending treasury remain unchanged until the target accepts.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn admin_reassign_fleet_owner(env: Env, admin: Address, fleet_id: u64, new_owner: Address) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        admin.require_auth();

        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        let fleet_key = DataKey::Fleet(fleet_id);
        let _: FleetProfile = env
            .storage()
            .persistent()
            .get(&fleet_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));
        let pending = PendingFleetOwnerReassignment {
            new_owner: new_owner.clone(),
            admin: admin.clone(),
        };
        let pending_key = DataKey::PendingFleetOwnerReassignment(fleet_id);
        env.storage().persistent().set(&pending_key, &pending);
        env.storage().persistent().extend_ttl(
            &pending_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.events().publish(
            (Symbol::new(&env, "fleet_owner_reassignment_proposed"),),
            (fleet_id, admin, new_owner),
        );
    }

    /// Cancel a pending owner reassignment proposal (Issue #830).
    ///
    /// Only the contract admin may call this — the same authority required to
    /// propose a reassignment via `admin_reassign_fleet_owner`. Cancelling
    /// clears the pending target so the fleet owner, signer configuration and
    /// treasury are left completely unchanged, and the previously proposed
    /// target can no longer accept the stale proposal.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn cancel_pending_owner_reassignment(env: Env, admin: Address, fleet_id: u64) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        admin.require_auth();

        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        let fleet_key = DataKey::Fleet(fleet_id);
        let _: FleetProfile = env
            .storage()
            .persistent()
            .get(&fleet_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        let pending_key = DataKey::PendingFleetOwnerReassignment(fleet_id);
        let pending: PendingFleetOwnerReassignment = env
            .storage()
            .persistent()
            .get(&pending_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::NoPendingOwnerReassignment));

        env.storage().persistent().remove(&pending_key);

        env.events().publish(
            (Symbol::new(&env, "fleet_owner_reassignment_cancelled"),),
            (fleet_id, admin, pending.new_owner),
        );
    }

    /// Accept a pending owner reassignment proposal (Issue #69).
    ///
    /// The proposed new owner must authorize this call. The pending proposal
    /// must still exist and must name the caller as the target, so a proposal
    /// that was replaced or cancelled (Issue #830) can never be accepted.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn accept_fleet_owner_reassignment(env: Env, fleet_id: u64, new_owner: Address) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        new_owner.require_auth();

        let fleet_key = DataKey::Fleet(fleet_id);
        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&fleet_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        let pending_key = DataKey::PendingFleetOwnerReassignment(fleet_id);
        let pending: PendingFleetOwnerReassignment = env
            .storage()
            .persistent()
            .get(&pending_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::NoPendingOwnerReassignment));

        if pending.new_owner != new_owner {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        if new_owner == profile.treasury {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        let old_owner = profile.owner.clone();

        profile.owner = new_owner.clone();
        let mut new_signers = soroban_sdk::Vec::new(&env);
        new_signers.push_back(new_owner.clone());
        profile.signers = new_signers;
        profile.signature_threshold = 1;

        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.storage().persistent().remove(&pending_key);

        // Discard any in-progress treasury change proposed by the evicted
        // owner so it cannot be finalized after ownership changes.
        let treasury_key = DataKey::PendingTreasury(fleet_id);
        if env.storage().persistent().has(&treasury_key) {
            env.storage().persistent().remove(&treasury_key);
        }

        env.events().publish(
            (events::fleet_owner_reassigned(&env),),
            FleetOwnerReassignedEvent {
                fleet_id,
                admin: pending.admin,
                old_owner,
                new_owner,
            },
        );
    }

    pub fn get_pending_fleet_owner_reassignment(
        env: Env,
        fleet_id: u64,
    ) -> Option<PendingFleetOwnerReassignment> {
        env.storage()
            .persistent()
            .get(&DataKey::PendingFleetOwnerReassignment(fleet_id))
    }

    /// Force-update a fleet's treasury address without the fleet owner's
    /// cooperation and without waiting for a timelock to expire.
    ///
    /// This is an emergency path for when a fleet treasury key is compromised.
    /// Only the contract admin may call this.  The function emits a dedicated
    /// `fleet_treasury_force_updated` event, distinguishable from both
    /// owner-initiated proposals (`fleet_treasury_change_proposed`) and
    /// owner-initiated confirmations (`fleet_treasury_updated`), so that
    /// off-chain monitors can distinguish emergency admin overrides from normal
    /// treasury updates.
    ///
    /// Scope of the recovery (Issue #842): this update only changes the fleet
    /// treasury used for *future* escrow payout snapshots.  Escrow creation
    /// stores the resolved payout destination in the escrow's
    /// `EscrowPayoutAddress`, and `payout_driver` honors that snapshot, so
    /// already-created escrows continue paying to their recorded address and
    /// are **not** redirected by this call.  Operators must not assume an
    /// emergency treasury update changes an already-recorded payout
    /// destination; to identify existing snapshotted payouts, inspect each
    /// escrow's stored `EscrowPayoutAddress`.
    ///
    /// If there is a pending owner-initiated treasury change in progress it is
    /// cleared, preventing it from overwriting the admin-set address after
    /// the emergency is resolved.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn admin_force_update_treasury(
        env: Env,
        admin: Address,
        fleet_id: u64,
        new_treasury: Address,
    ) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        admin.require_auth();

        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        let fleet_key = DataKey::Fleet(fleet_id);
        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&fleet_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if new_treasury == profile.owner || new_treasury == profile.treasury {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        let old_treasury = profile.treasury.clone();
        profile.treasury = new_treasury.clone();

        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Discard any in-progress owner-initiated pending change to prevent
        // it from overwriting this emergency update once its timelock expires.
        let pending_key = DataKey::PendingTreasury(fleet_id);
        if env.storage().persistent().has(&pending_key) {
            env.storage().persistent().remove(&pending_key);
        }

        env.events().publish(
            (events::fleet_treasury_force_updated(&env),),
            FleetTreasuryForceUpdatedEvent {
                fleet_id,
                admin,
                old_treasury,
                new_treasury,
            },
        );
    }

    // ── Issue #70 — treasury change timelock ──────────────────────────────────

    /// Propose a new treasury wallet for an existing fleet.  Only the fleet
    /// owner may call this.  The change does not take effect immediately:
    /// it becomes eligible for confirmation only after
    /// `TREASURY_CHANGE_TIMELOCK_SECONDS` have elapsed, giving active drivers
    /// advance notice (via the `fleet_treasury_change_proposed` event) before
    /// the treasury used for future escrow payout snapshots changes.  Escrows
    /// already created keep their stored `EscrowPayoutAddress` and are not
    /// redirected. Proposing again before
    /// confirmation overwrites the pending change and restarts the timelock.
    /// `co_signers` supplies any additional signer authorizations needed to
    /// satisfy the fleet's `signature_threshold` beyond `owner` alone — pass
    /// an empty vec for a threshold-1 fleet (the common case).
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn update_fleet_treasury(
        env: Env,
        owner: Address,
        fleet_id: u64,
        treasury: Address,
        co_signers: soroban_sdk::Vec<Address>,
    ) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        owner.require_auth();
        require_escrow_not_paused(&env);

        let profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if treasury == profile.owner || treasury == profile.treasury {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        require_signer_threshold(&env, &profile, &owner, &co_signers);

        let activates_at = env
            .ledger()
            .timestamp()
            .saturating_add(TREASURY_CHANGE_TIMELOCK_SECONDS);

        let pending_key = DataKey::PendingTreasury(fleet_id);
        let pending = PendingTreasuryChange {
            treasury: treasury.clone(),
            activates_at,
        };
        env.storage().persistent().set(&pending_key, &pending);
        env.storage().persistent().extend_ttl(
            &pending_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::fleet_treasury_change_proposed(&env),),
            FleetTreasuryChangeProposedEvent {
                fleet_id,
                owner,
                current_treasury: profile.treasury,
                proposed_treasury: treasury,
                activates_at,
            },
        );
    }

    /// Confirm a previously proposed treasury change once its timelock has
    /// elapsed, applying it to the fleet profile used by `get_payout_address`.
    /// Callable by anyone: the security guarantee is the elapsed delay, not
    /// caller identity, matching `reclaim_expired_escrow`'s permissionless
    /// finalization pattern.
    ///
    /// A deactivated fleet rejects the confirmation, exactly as
    /// `update_fleet_treasury` rejects the proposal. Without this check a
    /// treasury change proposed before `deactivate_fleet` could still be
    /// applied afterwards, mutating the `FleetProfile` of a fleet that is
    /// supposed to be frozen for historical auditing (Issue #467).
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn confirm_fleet_treasury_update(env: Env, fleet_id: u64) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        require_escrow_not_paused(&env);
        let pending_key = DataKey::PendingTreasury(fleet_id);
        let pending: PendingTreasuryChange = env
            .storage()
            .persistent()
            .get(&pending_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::NoPendingTreasuryChange));

        if env.ledger().timestamp() < pending.activates_at {
            panic_with_error!(&env, FaniLabError::TimelockNotElapsed);
        }

        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if pending.treasury == profile.owner || pending.treasury == profile.treasury {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        // A deactivated fleet's core configuration is frozen: a pending
        // treasury redirect proposed while the fleet was active must not be
        // applied once the fleet has been shut down (Issue #467).
        if !profile.active {
            panic_with_error!(&env, FleetError::FleetInactive);
        }

        profile.treasury = pending.treasury.clone();

        let fleet_key = DataKey::Fleet(fleet_id);
        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.storage().persistent().remove(&pending_key);

        env.events().publish(
            (events::fleet_treasury_updated(&env),),
            FleetTreasuryUpdatedEvent {
                fleet_id,
                owner: profile.owner,
                treasury: pending.treasury,
            },
        );
    }

    /// Return the pending treasury change for a fleet, if any, so off-chain
    /// clients (e.g. driver apps) can display the upcoming change to the
    /// treasury used for future escrow payout snapshots and its activation
    /// time.  Already-created escrows are unaffected: they pay to the
    /// `EscrowPayoutAddress` recorded when they were created.
    pub fn get_pending_treasury_update(env: Env, fleet_id: u64) -> Option<PendingTreasuryChange> {
        env.storage()
            .persistent()
            .get(&DataKey::PendingTreasury(fleet_id))
    }

    // ── Issue #68 — add_driver_to_fleet ───────────────────────────────────────

    /// Invite a driver to a fleet.  Only an authorized signer may call this.
    ///
    /// `caller` must be an authorized signer and must sign the transaction.
    /// Stores a `Pending` invite for `driver` under this fleet.
    /// If an identity contract is configured, the driver must already be
    /// registered there before an invitation can be issued.
    /// The driver must later call `accept_fleet_invite` to become active.
    /// `co_signers` supplies any additional signer authorizations needed to
    /// satisfy the fleet's `signature_threshold` beyond `caller` alone — pass
    /// an empty vec for a threshold-1 fleet (the common case).
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn add_driver_to_fleet(
        env: Env,
        caller: Address,
        fleet_id: u64,
        driver: Address,
        co_signers: soroban_sdk::Vec<Address>,
    ) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        caller.require_auth();
        require_escrow_not_paused(&env);

        let profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if !profile.active {
            panic_with_error!(&env, FleetError::FleetInactive);
        }

        require_signer_threshold(&env, &profile, &caller, &co_signers);
        require_registered_driver(&env, &driver);

        let invite_key = DataKey::DriverFleet(fleet_id, driver.clone());

        let expiry_key = DataKey::DriverInviteExpiry(fleet_id, driver.clone());
        let now = env.ledger().timestamp();

        // Guard: do not overwrite an existing invite or active membership.
        // Removed drivers may be re-invited, and an expired pending invite
        // may be replaced by a fresh invitation (Issue #829).
        if env.storage().persistent().has(&invite_key) {
            let existing: DriverFleetStatus = env.storage().persistent().get(&invite_key).unwrap();
            match existing {
                DriverFleetStatus::Pending => {
                    let expired = env
                        .storage()
                        .persistent()
                        .get::<_, PendingDriverInvite>(&expiry_key)
                        .is_some_and(|invite| now >= invite.expires_at);
                    if !expired {
                        panic_with_error!(&env, FleetError::DriverAlreadyInvited)
                    }
                }
                DriverFleetStatus::Active => {
                    panic_with_error!(&env, FleetError::DriverAlreadyActive)
                }
                DriverFleetStatus::Removed => {
                    // Allow re-inviting a previously removed driver.
                }
            }
        }

        // Record the pending invite and its expiry metadata.
        env.storage()
            .persistent()
            .set(&invite_key, &DriverFleetStatus::Pending);
        env.storage().persistent().extend_ttl(
            &invite_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        let expires_at = now.saturating_add(DRIVER_INVITE_VALIDITY_SECONDS);
        env.storage().persistent().set(
            &expiry_key,
            &PendingDriverInvite {
                invited_at: now,
                expires_at,
            },
        );
        env.storage().persistent().extend_ttl(
            &expiry_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Emit event.
        env.events().publish(
            (events::driver_invited(&env),),
            DriverInvitedEvent { fleet_id, driver },
        );
    }

    /// Return the expiry timestamp of a pending driver invitation, if one
    /// exists (Issue #829). Returns `None` when the driver has no pending
    /// invitation or no expiry metadata was recorded.
    pub fn get_driver_invite_expiry(env: Env, fleet_id: u64, driver: Address) -> Option<u64> {
        env.storage()
            .persistent()
            .get::<_, PendingDriverInvite>(&DataKey::DriverInviteExpiry(fleet_id, driver))
            .map(|invite| invite.expires_at)
    }

    // ── Issue #109 — cancel_invite ─────────────────────────────────────────────

    /// Cancel a driver's pending invite before it has been accepted.  Only an
    /// authorized signer may call this — the same authority required to issue
    /// the invite via `add_driver_to_fleet`.
    ///
    /// Unlike `remove_driver_from_fleet` (bilateral severance of an already
    /// active relationship), this withdraws an invite the driver never
    /// accepted, clearing the slot so the driver can be re-invited immediately.
    ///
    /// Consistent with `remove_driver_from_fleet`, the invite record is *not*
    /// deleted from persistent storage: it transitions to the terminal
    /// `Removed` state and its TTL is extended, preserving the historical
    /// record for on-chain audit (Issue #440).  `add_driver_to_fleet` treats
    /// `Removed` as re-invitable, so the driver can still be re-invited
    /// immediately afterward.
    /// `co_signers` supplies any additional signer authorizations needed to
    /// satisfy the fleet's `signature_threshold` beyond `owner` alone — pass
    /// an empty vec for a threshold-1 fleet (the common case).
    pub fn cancel_invite(
        env: Env,
        owner: Address,
        fleet_id: u64,
        driver: Address,
        co_signers: soroban_sdk::Vec<Address>,
    ) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        owner.require_auth();
        require_escrow_not_paused(&env);

        let profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        require_signer_threshold(&env, &profile, &owner, &co_signers);

        let invite_key = DataKey::DriverFleet(fleet_id, driver.clone());
        let status: DriverFleetStatus = env
            .storage()
            .persistent()
            .get(&invite_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::InviteNotFound));

        if status != DriverFleetStatus::Pending {
            panic_with_error!(&env, FleetError::DriverAlreadyActive);
        }

        // Transition to the terminal Removed state instead of deleting the
        // record, matching `remove_driver_from_fleet` so a cancelled invite
        // still leaves an on-chain audit trail (Issue #440).
        env.storage()
            .persistent()
            .set(&invite_key, &DriverFleetStatus::Removed);
        env.storage().persistent().extend_ttl(
            &invite_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // The invitation is no longer pending; drop its expiry metadata.
        env.storage()
            .persistent()
            .remove(&DataKey::DriverInviteExpiry(fleet_id, driver));
    }

    // ── Issue #69 — accept_fleet_invite ───────────────────────────────────────

    /// Accept a pending fleet invite.  The driver themselves must sign this
    /// transaction.  Transitions status from `Pending` → `Active` and
    /// increments `total_active_drivers` on the fleet profile.
    ///
    /// The accepting address must already have a `DriverProfile` in the
    /// configured identity_reputation_contract, otherwise the transition is
    /// rejected with `FleetError::DriverNotRegistered` (Issue #451). Only
    /// registered drivers can legally complete deliveries, so letting an
    /// unregistered address into the roster would permanently waste one of
    /// the `MAX_ROSTER_SIZE`-bounded roster slots. The check is skipped when
    /// no identity contract is configured.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn accept_fleet_invite(env: Env, fleet_id: u64, driver: Address) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        // Driver must authorise.
        driver.require_auth();
        require_escrow_not_paused(&env);
        require_registered_driver(&env, &driver);

        // Verify the fleet exists.
        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        // A fleet deactivated after the invite was issued must keep an
        // immutable roster: `add_driver_to_fleet` already rejects new
        // invitations once `profile.active` is false, so honouring an
        // outstanding invite here would inflate `total_active_drivers` on a
        // fleet that has shut down (Issue #456).
        if !profile.active {
            panic_with_error!(&env, FleetError::FleetInactive);
        }

        let invite_key = DataKey::DriverFleet(fleet_id, driver.clone());

        // Verify there is a pending invite.
        let status: DriverFleetStatus = env
            .storage()
            .persistent()
            .get(&invite_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::InviteNotFound));

        match status {
            DriverFleetStatus::Active => panic_with_error!(&env, FleetError::DriverAlreadyActive),
            DriverFleetStatus::Pending => {}
            DriverFleetStatus::Removed => panic_with_error!(&env, FleetError::InviteNotFound),
        }

        // Reject an expired invitation before any state mutation so roster
        // counts and `total_active_drivers` remain unchanged (Issue #829).
        let expiry_key = DataKey::DriverInviteExpiry(fleet_id, driver.clone());
        if let Some(invite) = env
            .storage()
            .persistent()
            .get::<_, PendingDriverInvite>(&expiry_key)
        {
            if env.ledger().timestamp() >= invite.expires_at {
                panic_with_error!(&env, FleetError::InviteExpired);
            }
        }

        // Guard against unbounded roster growth before changing membership state.
        if profile.total_active_drivers >= MAX_ROSTER_SIZE {
            panic_with_error!(&env, FleetError::RosterFull);
        }

        // Promote driver to active.
        env.storage()
            .persistent()
            .set(&invite_key, &DriverFleetStatus::Active);
        env.storage().persistent().extend_ttl(
            &invite_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // The invitation has been consumed; drop its expiry metadata.
        env.storage().persistent().remove(&expiry_key);

        // Update active driver count on the fleet profile.
        profile.total_active_drivers += 1;
        let fleet_key = DataKey::Fleet(fleet_id);
        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Membership changed: bump the roster generation so paged readers can
        // detect that their snapshot is stale (Issue #836).
        bump_roster_generation(&env, fleet_id);

        // Add the driver as one indexed roster entry. The previous active
        // count is the next free roster index.
        let roster_key = DataKey::FleetRoster(fleet_id, profile.total_active_drivers - 1);
        env.storage().persistent().set(&roster_key, &driver);
        env.storage().persistent().extend_ttl(
            &roster_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Emit event.
        env.events().publish(
            (events::invite_accepted(&env),),
            InviteAcceptedEvent { fleet_id, driver },
        );
    }

    // ── Issue #70 — remove_driver_from_fleet ──────────────────────────────────

    /// Remove a driver from a fleet.  Either a fleet signer or the driver
    /// themselves may call this function (bilateral severance).
    ///
    /// `caller` must be either an authorized signer or the driver being removed.
    /// Deletes the driver's fleet record and, if the driver was `Active`,
    /// decrements `total_active_drivers` on the fleet profile.
    /// `co_signers` supplies any additional signer authorizations needed to
    /// satisfy the fleet's `signature_threshold` beyond `caller` alone — pass
    /// an empty vec for a threshold-1 fleet (the common case) or when the
    /// driver is removing themselves (no authorization threshold applies).
    /// A self-removing driver is also removed from the signer set; this
    /// operation is rejected if that would leave fewer signers than the
    /// configured threshold.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn remove_driver_from_fleet(
        env: Env,
        fleet_id: u64,
        caller: Address,
        driver: Address,
        co_signers: soroban_sdk::Vec<Address>,
    ) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        // The caller must sign this transaction.
        caller.require_auth();
        require_escrow_not_paused(&env);

        // Verify caller is authorised: must be either an authorized signer or the driver.
        let is_driver = caller == driver;
        if !is_driver {
            require_signer_threshold(&env, &profile, &caller, &co_signers);
        }

        let invite_key = DataKey::DriverFleet(fleet_id, driver.clone());

        let status: DriverFleetStatus = env
            .storage()
            .persistent()
            .get(&invite_key)
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::InviteNotFound));

        let mut profile_changed = false;
        if is_driver && profile.signers.contains(&driver) {
            let remaining_signer_count = profile.signers.len() - 1;
            if remaining_signer_count < profile.signature_threshold {
                panic_with_error!(&env, FleetError::InvalidConfiguration);
            }

            let mut remaining_signers = soroban_sdk::Vec::new(&env);
            for signer in profile.signers.iter() {
                if signer != driver {
                    remaining_signers.push_back(signer);
                }
            }
            profile.signers = remaining_signers;
            profile_changed = true;
        }

        // Decrement active driver count only when the driver was active.
        if status == DriverFleetStatus::Active && profile.total_active_drivers > 0 {
            profile.total_active_drivers -= 1;
            profile_changed = true;
        }

        if profile_changed {
            let fleet_key = DataKey::Fleet(fleet_id);
            env.storage().persistent().set(&fleet_key, &profile);
            env.storage().persistent().extend_ttl(
                &fleet_key,
                ttl::LEDGER_TTL_THRESHOLD,
                ttl::LEDGER_TTL_EXTEND_TO,
            );
        }

        // Transition to Removed terminal state instead of deleting, preserving historical record.
        env.storage()
            .persistent()
            .set(&invite_key, &DriverFleetStatus::Removed);
        env.storage().persistent().extend_ttl(
            &invite_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Any pending invitation metadata is no longer relevant.
        env.storage()
            .persistent()
            .remove(&DataKey::DriverInviteExpiry(fleet_id, driver.clone()));

        // Membership changed: bump the roster generation so paged readers can
        // detect that their snapshot is stale (Issue #836).
        bump_roster_generation(&env, fleet_id);

        // Remove the driver from the indexed roster and compact the remaining
        // entries so enumeration stays contiguous without rewriting one large value.
        if status == DriverFleetStatus::Active {
            let roster_len = profile.total_active_drivers + 1;
            let mut removed_index = None;
            for index in 0..roster_len {
                let roster_key = DataKey::FleetRoster(fleet_id, index);
                if env
                    .storage()
                    .persistent()
                    .get::<_, Address>(&roster_key)
                    .is_some_and(|existing| existing == driver)
                {
                    removed_index = Some(index);
                    break;
                }
            }

            if let Some(index) = removed_index {
                let last_index = roster_len - 1;
                if index != last_index {
                    // Swap the last driver into the removed slot.
                    let last_key = DataKey::FleetRoster(fleet_id, last_index);
                    let removed_slot_key = DataKey::FleetRoster(fleet_id, index);
                    let last_driver: Address = env
                        .storage()
                        .persistent()
                        .get(&last_key)
                        .unwrap_or_else(|| {
                            panic_with_error!(&env, FleetError::InternalStorageError)
                        });
                    env.storage()
                        .persistent()
                        .set(&removed_slot_key, &last_driver);
                    env.storage().persistent().extend_ttl(
                        &removed_slot_key,
                        ttl::LEDGER_TTL_THRESHOLD,
                        ttl::LEDGER_TTL_EXTEND_TO,
                    );
                }
                // Delete the now-vacant last slot.
                env.storage()
                    .persistent()
                    .remove(&DataKey::FleetRoster(fleet_id, last_index));
            }
        }

        // Emit event.
        env.events().publish(
            (events::driver_removed(&env),),
            DriverRemovedEvent { fleet_id, driver },
        );
    }

    // ── Issue #72 — get_payout_address ───────────────────────────────────────

    /// Return the address that the escrow_contract should route funds to for a
    /// given driver and fleet.
    ///
    /// Returns the fleet's treasury if the driver is an active member of that
    /// fleet, otherwise returns the driver's own address.
    ///
    /// This is consulted when an escrow is created and the result is stored as
    /// the escrow's `EscrowPayoutAddress`; `payout_driver` then honors that
    /// snapshot.  Changing the fleet treasury therefore affects only future
    /// escrow snapshots, not already-created escrows.
    #[allow(deprecated)]
    pub fn get_payout_address(env: Env, driver: Address, fleet_id: u64) -> Address {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        let status: Option<DriverFleetStatus> = env
            .storage()
            .persistent()
            .get(&DataKey::DriverFleet(fleet_id, driver.clone()));

        match status {
            Some(DriverFleetStatus::Active) => {
                let profile: Option<FleetProfile> = env
                    .storage()
                    .persistent()
                    .get(&DataKey::Fleet(fleet_id));
                match profile {
                    Some(profile) if profile.active => profile.treasury,
                    // An inactive fleet and a missing fleet profile both fall
                    // back to the driver's own address — publish the
                    // routing-fallback event in both cases so off-chain
                    // monitors can observe the downgrade.  Previously an
                    // inactive fleet fell back silently, hiding the routing
                    // change from event consumers.
                    Some(_) | None => {
                        env.events().publish(
                            (events::payout_routing_fallback(&env),),
                            PayoutRoutingFallbackEvent {
                                fleet_id,
                                driver: driver.clone(),
                            },
                        );
                        driver
                    }
                }
            }
            Some(DriverFleetStatus::Pending) | Some(DriverFleetStatus::Removed) | None => driver,
        }
    }

    /// Return the status of a driver within a fleet, or `None` if no record
    /// exists.  Useful for off-chain queries and integration tests.
    pub fn get_driver_fleet_status(
        env: Env,
        fleet_id: u64,
        driver: Address,
    ) -> Option<DriverFleetStatus> {
        env.storage()
            .persistent()
            .get(&DataKey::DriverFleet(fleet_id, driver))
    }

    /// Return one page of the active driver roster for a fleet.
    ///
    /// The roster is stored as individually keyed entries
    /// (`DataKey::FleetRoster(fleet_id, index)`), so enumerating it in a single
    /// call would issue one persistent read per driver and unconditionally
    /// exceed Soroban's ledger read-entry limits for large fleets (Issue
    /// #442).  Callers therefore pass an `offset` and a `limit`; the limit is
    /// clamped to [`MAX_ROSTER_PAGE_SIZE`] so a single invocation can never
    /// read an unbounded number of entries.
    ///
    /// The returned page is clamped to the fleet's actual active driver count.
    /// Returns an empty Vec if no drivers are active in the fleet or if
    /// `offset` is past the end of the roster.
    ///
    /// # Consistency across pages (Issue #836)
    ///
    /// Removing a driver compacts the roster by swapping the last member into
    /// the vacated slot, so a client paging through the roster while
    /// membership changes can miss or repeat drivers.  Every membership
    /// mutation (`add_driver_to_fleet`, `accept_fleet_invite`,
    /// `remove_driver_from_fleet`, `cancel_invite`) increments the fleet's
    /// roster generation, which is returned alongside the page.
    ///
    /// Clients MUST compare the returned generation across pages and, when it
    /// changes, discard the pages collected so far and restart enumeration
    /// from `offset = 0`.  The generation can also be read on its own via
    /// [`Self::get_roster_generation`].
    pub fn get_fleet_roster(
        env: Env,
        fleet_id: u64,
        offset: u32,
        limit: u32,
    ) -> RosterPage {
        let mut roster = soroban_sdk::Vec::new(&env);
        let active_count = env
            .storage()
            .persistent()
            .get::<_, FleetProfile>(&DataKey::Fleet(fleet_id))
            .map(|profile| profile.total_active_drivers)
            .unwrap_or(0);

        // Clamp both ends of the window so neither an offset past the end nor
        // an oversized limit can drive unbounded reads.
        let page_size = limit.min(MAX_ROSTER_PAGE_SIZE);
        let end = offset.saturating_add(page_size).min(active_count);

        for index in offset..end {
            if let Some(driver) = env
                .storage()
                .persistent()
                .get::<_, Address>(&DataKey::FleetRoster(fleet_id, index))
            {
                roster.push_back(driver);
            }
        }
        RosterPage {
            generation: get_roster_generation_value(&env, fleet_id),
            drivers: roster,
        }
    }

    /// Return the current roster generation for a fleet (Issue #836).
    ///
    /// The generation starts at 0 and is incremented on every membership
    /// mutation.  Clients paging through [`Self::get_fleet_roster`] must
    /// compare the generation across pages and restart enumeration from
    /// `offset = 0` whenever it changes.
    pub fn get_roster_generation(env: Env, fleet_id: u64) -> u64 {
        get_roster_generation_value(&env, fleet_id)
    }

    /// Configure multi-signature requirements for a fleet.
    /// Only the fleet owner may call this. Sets the authorized signers and
    /// signature threshold for treasury and driver removal actions.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn configure_signers(
        env: Env,
        owner: Address,
        fleet_id: u64,
        signers: soroban_sdk::Vec<Address>,
        threshold: u32,
        co_signers: soroban_sdk::Vec<Address>,
    ) {
        env.storage().instance().extend_ttl(ttl::LEDGER_TTL_THRESHOLD, ttl::LEDGER_TTL_EXTEND_TO);
        owner.require_auth();
        require_escrow_not_paused(&env);

        let mut profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        if profile.owner != owner {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        require_signer_threshold(&env, &profile, &owner, &co_signers);

        // Issue #463: reject an oversized signer vector before it can be
        // persisted, so the profile never grows past the point where loading
        // it would exceed Soroban's deserialization budget and brick the fleet.
        if signers.len() > MAX_SIGNERS_PER_FLEET {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        let mut unique_signers = soroban_sdk::Vec::new(&env);
        for i in 0..signers.len() {
            if let Some(signer) = signers.get(i) {
                if unique_signers.contains(&signer) {
                    panic_with_error!(&env, FleetError::InvalidConfiguration);
                }
                unique_signers.push_back(signer);
            }
        }

        if threshold == 0 || threshold > signers.len() {
            panic_with_error!(&env, FleetError::InvalidConfiguration);
        }

        profile.signers = signers;
        profile.signature_threshold = threshold;

        let fleet_key = DataKey::Fleet(fleet_id);
        env.storage().persistent().set(&fleet_key, &profile);
        env.storage().persistent().extend_ttl(
            &fleet_key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (Symbol::new(&env, "signers_configured"),),
            (fleet_id, owner, threshold),
        );
    }

    /// Get the signers and threshold for a fleet.
    pub fn get_fleet_signers(env: Env, fleet_id: u64) -> (soroban_sdk::Vec<Address>, u32) {
        let profile: FleetProfile = env
            .storage()
            .persistent()
            .get(&DataKey::Fleet(fleet_id))
            .unwrap_or_else(|| panic_with_error!(&env, FleetError::FleetNotFound));

        (profile.signers, profile.signature_threshold)
    }
}

#[cfg(test)]
mod test;
