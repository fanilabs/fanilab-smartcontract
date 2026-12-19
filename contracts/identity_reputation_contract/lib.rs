#![no_std]

use shared_types::{
    events, is_admin, ttl, DriverProfile, DriverRegisteredEvent, DriverReinstatedEvent,
    DriverStatus, DriverSuspendedEvent, FaniLabError, KycStatusUpdatedEvent,
    PendingPeerContractChange, ReputationAwardedEvent, ReputationDecreasedEvent,
    ReputationIncreasedEvent, StorageKey, UserProfile, UserRegisteredEvent,
};
use soroban_sdk::{contract, contractimpl, contracttype, panic_with_error, Address, Env};

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ReputationConfig {
    pub base_points: u32,
    pub heavy_cargo_points: u32,
    pub fragile_points: u32,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    UserProfile(Address),
    DriverProfile(Address),
    AuthorizedContract(Address),
    DeliveryContract,
    PendingDeliveryContract,
    DisputeContract,
    EscrowContract,
    ReputationConfig,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum DriverTier {
    Bronze,
    Silver,
    Gold,
}

const MAX_REPUTATION: u32 = 100;
#[rustfmt::skip]
fn reputation_up(score: u32, points: u32) -> u32 { score.saturating_add(points).min(MAX_REPUTATION) }
#[rustfmt::skip]
fn reputation_down(score: u32, points: u32) -> u32 { score.saturating_sub(points) }
const GOLD_TIER_THRESHOLD: u32 = 75;
// Enterprise eligibility is intentionally tied to reaching the Gold tier.
const ENTERPRISE_THRESHOLD: u32 = GOLD_TIER_THRESHOLD;
// Lower bound of the Silver tier: a driver scoring at or above this value (but
// below GOLD_TIER_THRESHOLD) is Silver; below it they are Bronze.
const SILVER_TIER_THRESHOLD: u32 = 50;
// A newly registered driver intentionally starts at the bottom of the Silver
// tier. Deriving the starting score from SILVER_TIER_THRESHOLD makes that policy
// explicit and keeps the two values coupled: the tier boundary and the starting
// score can only ever move together, so neither can silently reclassify every
// new driver relative to the other.
const INITIAL_REPUTATION_SCORE: u32 = SILVER_TIER_THRESHOLD;
const HEAVY_CARGO_GRAMS: u32 = 5000;
const DEFAULT_BASE_POINTS: u32 = 5;
const DEFAULT_HEAVY_CARGO_POINTS: u32 = 3;
const DEFAULT_FRAGILE_POINTS: u32 = 2;

fn require_escrow_not_paused(env: &Env) {
    let delivery_contract: Address = env
        .storage()
        .instance()
        .get(&DataKey::DeliveryContract)
        .unwrap_or_else(|| panic_with_error!(env, FaniLabError::NotInitialized));
    let escrow_contract: Address = env.invoke_contract(
        &delivery_contract,
        &soroban_sdk::Symbol::new(env, "get_escrow_contract"),
        soroban_sdk::vec![env],
    );
    let paused: bool = env.invoke_contract(
        &escrow_contract,
        &soroban_sdk::Symbol::new(env, "is_paused"),
        soroban_sdk::vec![env],
    );
    if paused {
        panic_with_error!(env, FaniLabError::ProtocolPaused);
    }
}

/// A suspended driver's profile is frozen for audit purposes: the reputation
/// minting entry points (`increase_reputation`, `award_reputation`) must
/// reject updates while `DriverStatus::Suspended` is set.  Penalties
/// (`decrease_reputation`) deliberately do **not** use this gate — disciplinary
/// action, e.g. a dispute ruling against the driver, must still land while the
/// driver is suspended, otherwise suspension would shield wrongdoers from
/// punishment.
fn require_driver_not_suspended(env: &Env, profile: &DriverProfile) {
    if profile.status == DriverStatus::Suspended {
        panic_with_error!(env, FaniLabError::InvalidState);
    }
}

#[contract]
pub struct IdentityReputationContract;

#[contractimpl]
impl IdentityReputationContract {
    pub fn init(env: Env, admin: Address, delivery_contract: Address, dispute_contract: Address) {
        if env.storage().instance().has(&StorageKey::Admin) {
            panic_with_error!(&env, FaniLabError::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&StorageKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::DeliveryContract, &delivery_contract);
        env.storage()
            .instance()
            .set(&DataKey::DisputeContract, &dispute_contract);

        // Register the initial two authorized contracts through the allowlist so
        // they can be revoked or rotated later without a contract migration.
        for contract_addr in [delivery_contract, dispute_contract] {
            let key = DataKey::AuthorizedContract(contract_addr);
            env.storage().persistent().set(&key, &true);
            env.storage().persistent().extend_ttl(
                &key,
                ttl::LEDGER_TTL_THRESHOLD,
                ttl::LEDGER_TTL_EXTEND_TO,
            );
        }
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&StorageKey::Admin)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized))
    }

    /// Grant or revoke a contract's ability to adjust driver reputation.
    /// Publishes `authorized_contract_updated` so allowlist changes are
    /// visible to indexers and monitoring (Issue #465).
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_authorized_contract(
        env: Env,
        admin: Address,
        contract_addr: Address,
        authorized: bool,
    ) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let key = DataKey::AuthorizedContract(contract_addr.clone());
        if authorized {
            env.storage().persistent().set(&key, &true);
            env.storage().persistent().extend_ttl(
                &key,
                ttl::LEDGER_TTL_THRESHOLD,
                ttl::LEDGER_TTL_EXTEND_TO,
            );
        } else {
            env.storage().persistent().remove(&key);
        }
        env.events().publish(
            (events::authorized_contract_updated(&env),),
            (admin, contract_addr, authorized),
        );
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_reputation_config(env: Env, admin: Address, config: ReputationConfig) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        // Upper-bound validation: each point field must not exceed MAX_REPUTATION.
        // A single-delivery point award above MAX_REPUTATION is nonsensical — it
        // would allow one delivery to pin any driver at the tier ceiling,
        // destroying reputation scaling economics (Issue #391).
        if config.base_points > MAX_REPUTATION
            || config.heavy_cargo_points > MAX_REPUTATION
            || config.fragile_points > MAX_REPUTATION
        {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }

        // Lower-bound validation: zero-point awards are no-ops and indicate a
        // misconfigured transaction rather than intentional policy.
        if config.base_points == 0 {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }

        env.storage()
            .instance()
            .set(&DataKey::ReputationConfig, &config);
        env.events()
            .publish((events::reputation_config_updated(&env),), (admin, config));
    }

    pub fn get_reputation_config(env: Env) -> ReputationConfig {
        env.storage()
            .instance()
            .get(&DataKey::ReputationConfig)
            .unwrap_or(ReputationConfig {
                base_points: DEFAULT_BASE_POINTS,
                heavy_cargo_points: DEFAULT_HEAVY_CARGO_POINTS,
                fragile_points: DEFAULT_FRAGILE_POINTS,
            })
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_delivery_contract(env: Env, admin: Address, delivery_contract: Address) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        let activates_at = env
            .ledger()
            .timestamp()
            .saturating_add(shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS);
        env.storage().instance().set(
            &DataKey::PendingDeliveryContract,
            &PendingPeerContractChange {
                address: delivery_contract.clone(),
                proposed_by: admin.clone(),
                activates_at,
            },
        );
        env.storage().instance().extend_ttl(
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.events().publish(
            (soroban_sdk::Symbol::new(&env, "delivery_contract_change_proposed"),),
            (admin, delivery_contract, activates_at),
        );
    }

    #[allow(deprecated)]
    pub fn confirm_delivery_contract(env: Env) {
        let pending: PendingPeerContractChange = env
            .storage()
            .instance()
            .get(&DataKey::PendingDeliveryContract)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NoPendingContractChange));
        if env.ledger().timestamp() < pending.activates_at {
            panic_with_error!(&env, FaniLabError::ContractChangeTimelockNotElapsed);
        }
        env.storage()
            .instance()
            .set(&DataKey::DeliveryContract, &pending.address);
        env.storage()
            .instance()
            .remove(&DataKey::PendingDeliveryContract);
        env.storage().instance().extend_ttl(
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );
        env.events().publish(
            (events::delivery_contract_updated(&env),),
            (pending.proposed_by, pending.address),
        );
    }

    pub fn get_pending_delivery_contract(env: Env) -> Option<PendingPeerContractChange> {
        env.storage()
            .instance()
            .get(&DataKey::PendingDeliveryContract)
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn set_dispute_contract(env: Env, admin: Address, dispute_contract: Address) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        env.storage()
            .instance()
            .set(&DataKey::DisputeContract, &dispute_contract);
        env.events().publish(
            (events::dispute_contract_updated(&env),),
            (admin, dispute_contract),
        );
    }

    pub fn get_delivery_contract(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::DeliveryContract)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized))
    }

    pub fn get_dispute_contract(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::DisputeContract)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::NotInitialized))
    }

    pub fn is_authorized_contract(env: Env, contract_addr: Address) -> bool {
        let key = DataKey::AuthorizedContract(contract_addr);
        // Read-only check: TTL extension is intentionally omitted here.
        // Extending TTL inside a query function incurs unexpected write fees
        // and violates read-only semantics (Issue #392). TTL extension happens
        // in set_authorized_contract, which is the only mutating path for
        // authorization data.
        env.storage().persistent().get(&key).unwrap_or(false)
    }

    pub fn has_driver_profile(env: Env, driver: Address) -> bool {
        let key = DataKey::DriverProfile(driver);
        env.storage()
            .persistent()
            .get::<_, DriverProfile>(&key)
            .is_some()
    }

    /// Register a new driver profile, or return the existing one.
    ///
    /// Idempotent by design, mirroring `register_user`: when a profile already
    /// exists for `driver` it is returned unchanged (no event, no state
    /// mutation). This preserves the suspension invariant — a suspended driver
    /// cannot reset their score by re-registering, because re-registration is a
    /// no-op — while removing the `AlreadyInitialized` panic that forced
    /// cross-contract callers (e.g. `fleet_management_contract::register_fleet`)
    /// to defend with their own `has_driver_profile` pre-checks.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn register_driver(env: Env, driver: Address) -> DriverProfile {
        driver.require_auth();
        let key = DataKey::DriverProfile(driver.clone());
        if let Some(existing) = env.storage().persistent().get::<_, DriverProfile>(&key) {
            return existing;
        }

        let profile = DriverProfile {
            address: driver.clone(),
            deliveries_completed: 0,
            reputation_score: INITIAL_REPUTATION_SCORE,
            registered_at: env.ledger().timestamp(),
            kyc_verified: false,
            status: DriverStatus::Active,
        };

        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::driver_registered(&env),),
            DriverRegisteredEvent {
                driver,
                kyc_verified: profile.kyc_verified,
                starting_score: profile.reputation_score,
            },
        );

        profile
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn register_user(env: Env, user: Address) -> UserProfile {
        user.require_auth();
        let registered_at = env.ledger().timestamp();

        let profile = UserProfile {
            address: user.clone(),
            registered_at,
        };

        let key = DataKey::UserProfile(user.clone());
        if env.storage().persistent().has(&key) {
            return env.storage().persistent().get(&key).unwrap();
        }

        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::user_registered(&env),),
            UserRegisteredEvent { user },
        );

        profile
    }

    pub fn get_user_profile(env: Env, user: Address) -> UserProfile {
        let key = DataKey::UserProfile(user);
        let profile: UserProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));
        profile
    }

    pub fn has_user_profile(env: Env, user: Address) -> bool {
        let key = DataKey::UserProfile(user);
        env.storage().persistent().has(&key)
    }

    pub fn get_driver_profile(env: Env, driver: Address) -> DriverProfile {
        let key = DataKey::DriverProfile(driver);
        let profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));
        profile
    }

    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn update_driver_kyc_status(env: Env, admin: Address, driver: Address, kyc_verified: bool) {
        admin.require_auth();
        // Issue #458: deliberately NOT gated on require_escrow_not_paused.
        // KYC moderation is global identity data, independent of the escrow
        // lifecycle, so it must stay administrable during an escrow pause.

        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        let key = DataKey::DriverProfile(driver.clone());
        let mut profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));

        profile.kyc_verified = kyc_verified;

        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::kyc_status_updated(&env),),
            KycStatusUpdatedEvent {
                driver,
                kyc_verified,
            },
        );
    }

    /// Credit a driver for a completed delivery.
    ///
    /// Rejected with `InvalidState` while the driver is suspended — a frozen
    /// profile must not gain reputation until `reinstate_driver` restores it.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn increase_reputation(
        env: Env,
        caller: Address,
        driver: Address,
        delivery_id: u64,
        weight_grams: u32,
        fragile: bool,
    ) {
        let delivery_contract = Self::get_delivery_contract(env.clone());
        let dispute_contract = Self::get_dispute_contract(env.clone());
        if caller != delivery_contract && caller != dispute_contract {
            require_escrow_not_paused(&env);
        }
        if !Self::is_authorized_contract(env.clone(), caller.clone()) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        caller.require_auth();

        let key = DataKey::DriverProfile(driver.clone());
        let mut profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));

        require_driver_not_suspended(&env, &profile);

        let config = Self::get_reputation_config(env.clone());

        // Issue #437: accumulate the per-delivery point total with saturating
        // addition. `points` is derived from admin-configurable
        // `ReputationConfig` fields; a raw `+=` here is an unchecked `u32`
        // addition that can overflow (and panic, since the release profile
        // enables `overflow-checks`) if a large `base_points` /
        // `heavy_cargo_points` / `fragile_points` is ever configured. An
        // overflow here would permanently brick reputation credit for every
        // subsequent delivery. Saturating keeps the total well-defined and
        // leaves the actual score update to `reputation_up`, which is the
        // single place the `MAX_REPUTATION` ceiling is applied.
        let mut points: u32 = config.base_points;
        if weight_grams > HEAVY_CARGO_GRAMS {
            points = points.saturating_add(config.heavy_cargo_points);
        }
        if fragile {
            points = points.saturating_add(config.fragile_points);
        }

        let previous_score = profile.reputation_score;
        let new_score = reputation_up(previous_score, points);
        let applied_delta = new_score as i64 - previous_score as i64;
        profile.reputation_score = new_score;
        profile.deliveries_completed += 1;

        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Event compatibility: `points` remains the requested adjustment, while
        // `applied_delta`, `previous_score` and `new_score` expose the clamped
        // result. Consumers can derive scores from events and stay consistent
        // with contract state: previous_score + applied_delta == new_score.
        env.events().publish(
            (events::reputation_increased(&env),),
            ReputationIncreasedEvent {
                driver,
                delivery_id,
                points,
                applied_delta,
                previous_score,
                new_score,
            },
        );
    }

    /// Penalize a driver by `points` (e.g. after an adverse dispute ruling).
    ///
    /// Deliberately **not** gated on driver suspension: penalties must still
    /// land while a driver is suspended, otherwise suspension would shield
    /// wrongdoers from punishment. Only the reputation-minting entry points
    /// (`increase_reputation`, `award_reputation`) freeze on suspension.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn decrease_reputation(env: Env, caller: Address, driver: Address, points: u32) {
        let delivery_contract = Self::get_delivery_contract(env.clone());
        let dispute_contract = Self::get_dispute_contract(env.clone());
        if caller != delivery_contract && caller != dispute_contract {
            require_escrow_not_paused(&env);
        }
        if !Self::is_authorized_contract(env.clone(), caller.clone()) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        caller.require_auth();

        let key = DataKey::DriverProfile(driver.clone());
        let mut profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));

        let previous_score = profile.reputation_score;
        let new_score = reputation_down(previous_score, points);
        let applied_delta = new_score as i64 - previous_score as i64;
        profile.reputation_score = new_score;

        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Event compatibility: `points` remains the requested adjustment, while
        // `applied_delta`, `previous_score` and `new_score` expose the clamped
        // result. Consumers can derive scores from events and stay consistent
        // with contract state: previous_score + applied_delta == new_score.
        env.events().publish(
            (events::reputation_decreased(&env),),
            ReputationDecreasedEvent {
                driver,
                points,
                applied_delta,
                previous_score,
                new_score,
            },
        );
    }

    /// Apply a flat reputation award to a driver, mirroring `decrease_reputation`.
    ///
    /// Unlike `increase_reputation`, this does **not** derive points from cargo
    /// weight/fragility and does **not** increment `deliveries_completed` — a
    /// dispute ruling in the driver's favour is not a delivery completion, and
    /// counting it as one would double-count if the delivery is later confirmed.
    /// The resulting score is still capped at `MAX_REPUTATION`.
    ///
    /// Rejected with `InvalidState` while the driver is suspended — a frozen
    /// profile must not gain reputation until `reinstate_driver` restores it.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional; tracked in SOROBAN_SDK_27_MIGRATION.md#event-system-migration (Issue #114)
    pub fn award_reputation(env: Env, caller: Address, driver: Address, points: u32) {
        let delivery_contract = Self::get_delivery_contract(env.clone());
        let dispute_contract = Self::get_dispute_contract(env.clone());
        if caller != delivery_contract && caller != dispute_contract {
            require_escrow_not_paused(&env);
        }
        if !Self::is_authorized_contract(env.clone(), caller.clone()) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }
        caller.require_auth();

        let key = DataKey::DriverProfile(driver.clone());
        let mut profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));

        require_driver_not_suspended(&env, &profile);

        let previous_score = profile.reputation_score;
        let new_score = reputation_up(previous_score, points);
        let applied_delta = new_score as i64 - previous_score as i64;
        profile.reputation_score = new_score;

        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        // Event compatibility: `points` remains the requested adjustment, while
        // `applied_delta`, `previous_score` and `new_score` expose the clamped
        // result. Consumers can derive scores from events and stay consistent
        // with contract state: previous_score + applied_delta == new_score.
        env.events().publish(
            (events::reputation_awarded(&env),),
            ReputationAwardedEvent {
                driver,
                points,
                applied_delta,
                previous_score,
                new_score,
            },
        );
    }

    pub fn get_driver_tier(env: Env, driver: Address) -> DriverTier {
        let profile = Self::get_driver_profile(env, driver);
        let score = profile.reputation_score;
        if score >= GOLD_TIER_THRESHOLD {
            DriverTier::Gold
        } else if score >= SILVER_TIER_THRESHOLD {
            DriverTier::Silver
        } else {
            DriverTier::Bronze
        }
    }

    pub fn is_eligible_for_enterprise(env: Env, driver: Address) -> bool {
        let profile = Self::get_driver_profile(env, driver);
        profile.reputation_score >= ENTERPRISE_THRESHOLD
    }

    // ── Driver suspension lifecycle ───────────────────────────────────────────

    /// Suspend a registered driver.
    ///
    /// Sets `DriverProfile.status` to `DriverStatus::Suspended`.  The profile
    /// record is preserved — history (reputation, deliveries, KYC) is never
    /// erased.  This prevents a suspended driver from calling `register_driver`
    /// again to reset their score, since that function is idempotent and
    /// returns the existing profile unchanged.
    ///
    /// Reputation minting (`increase_reputation`, `award_reputation`) is
    /// rejected with `InvalidState` while the driver is suspended; penalties
    /// (`decrease_reputation`) still apply.  Gating `assign_driver` on
    /// suspension status lives in `delivery_contract`.
    ///
    /// **Authorization:** Admin or an authorized contract.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional
    pub fn suspend_driver(env: Env, caller: Address, driver: Address) {
        caller.require_auth();
        if !is_admin(&env, &caller)
            && !Self::is_authorized_contract(env.clone(), caller.clone())
        {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        let key = DataKey::DriverProfile(driver.clone());
        let mut profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));

        if profile.status == DriverStatus::Suspended {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }

        profile.status = DriverStatus::Suspended;
        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::driver_suspended(&env),),
            DriverSuspendedEvent {
                driver,
                admin: caller,
            },
        );
    }

    /// Reinstate a previously suspended driver.
    ///
    /// Sets `DriverProfile.status` back to `DriverStatus::Active`.  All
    /// accumulated reputation and delivery history is retained.
    ///
    /// **Authorization:** Admin only.
    #[allow(deprecated)] // events().publish() is deprecated in SDK 27.0.0 but still functional
    pub fn reinstate_driver(env: Env, admin: Address, driver: Address) {
        admin.require_auth();
        if !is_admin(&env, &admin) {
            panic_with_error!(&env, FaniLabError::Unauthorized);
        }

        let key = DataKey::DriverProfile(driver.clone());
        let mut profile: DriverProfile = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(&env, FaniLabError::ProviderNotFound));

        if profile.status != DriverStatus::Suspended {
            panic_with_error!(&env, FaniLabError::InvalidState);
        }

        profile.status = DriverStatus::Active;
        env.storage().persistent().set(&key, &profile);
        env.storage().persistent().extend_ttl(
            &key,
            ttl::LEDGER_TTL_THRESHOLD,
            ttl::LEDGER_TTL_EXTEND_TO,
        );

        env.events().publish(
            (events::driver_reinstated(&env),),
            DriverReinstatedEvent {
                driver,
                admin,
            },
        );
    }

    /// Returns `true` if the driver's profile exists and is currently suspended.
    pub fn is_driver_suspended(env: Env, driver: Address) -> bool {
        let key = DataKey::DriverProfile(driver);
        let profile: Option<DriverProfile> = env.storage().persistent().get(&key);
        matches!(profile.map(|p| p.status), Some(DriverStatus::Suspended))
    }
}

#[cfg(test)]
mod test;
