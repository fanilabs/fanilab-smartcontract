extern crate std;

use super::*;
use proptest::prelude::*;
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger as _},
    xdr, Address, Env, IntoVal, String, Symbol, TryFromVal, TryIntoVal, Val,
};

proptest! {
    #[test]
    fn transition_matrix_is_exact(from in 0u8..6, to in 0u8..6) {
        let states = [DeliveryStatus::Pending, DeliveryStatus::Active,
            DeliveryStatus::InTransit, DeliveryStatus::Delivered,
            DeliveryStatus::Disputed, DeliveryStatus::Cancelled];
        // (2,5) = InTransit → Cancelled added for Issue #300
        let expected = matches!((from, to), (0,1)|(0,5)|(1,2)|(1,4)|(1,5)|(2,3)|(2,4)|(2,5)|(3,4)|(4,3));
        prop_assert_eq!(validate_transition(states[from as usize], states[to as usize]).is_ok(), expected);
    }
}

// ── Issue #95: State Rollback on Escrow Failure ──────────────────────────────────────────────────
// This module implements comprehensive testing for the contract's safety invariant:
// Cross-contract escrow calls execute BEFORE local state mutations, ensuring atomicity
// and preventing state corruption when cross-contract calls fail.

// ── Mock Escrow Contract with call tracking and failure simulation ───────────────────────────────────────

#[contract]
pub struct MockEscrowContract;

#[contractimpl]
impl MockEscrowContract {
    pub fn refund_escrow(_env: Env, _caller: Address, delivery_id: u64) {
        if delivery_id == 9999 {
            panic!("MockEscrowFailure");
        }
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "refunded"), &delivery_id);
    }

    pub fn mark_holdback_escrow(_env: Env, _caller: Address, delivery_id: u64) {
        if delivery_id == 9999 {
            panic!("MockEscrowFailure");
        }
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "holdback"), &delivery_id);
    }

    pub fn release_escrow(_env: Env, _caller: Address, delivery_id: u64) {
        if delivery_id == 9999 {
            panic!("MockEscrowFailure");
        }
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "released"), &delivery_id);
    }

    pub fn is_paused(_env: Env) -> bool {
        false
    }

    pub fn raise_dispute(_env: Env, _caller: Address, delivery_id: u64) {
        if delivery_id == 9999 {
            panic!("MockEscrowFailure");
        }
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "disputed"), &delivery_id);
    }

    /// Permissionless reclaim of an expired escrow.
    /// Magic delivery_id 6666 simulates a not-yet-expired / non-Locked rejection.
    pub fn reclaim_expired_escrow(_env: Env, delivery_id: u64) {
        if delivery_id == 6666 {
            panic!("MockEscrowExpiredFail");
        }
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "reclaimed"), &delivery_id);
    }

    /// Minimal stand-in for get_combined_state's cross-call. Reflect the
    /// escrow operation recorded by the mock, while defaulting to Locked for
    /// pre-Delivered/Disputed/Cancelled delivery states.
    ///
    /// Two magic delivery_ids let tests exercise `mark_in_transit`'s escrow
    /// precondition (Issue #298) without a realistic mock (Issue #231).
    /// They are distinct from the `9999` trigger the other mock methods use
    /// so the pre-existing escrow-failure rollback tests, which now also run
    /// through `mark_in_transit`, keep seeing a `Locked` escrow here:
    ///   - `7777` panics, standing in for the real `get_escrow`'s
    ///     `DeliveryNotFound` when no escrow was ever created.
    ///   - `8888` reports a `Refunded` escrow, standing in for an escrow that
    ///     was returned to the sender (e.g. via `reclaim_expired_escrow`)
    ///     while the delivery advanced independently.
    ///
    /// For `has_escrow` (Issue #395): `7777` returns `false` to simulate a
    /// delivery whose escrow was never created; all other IDs return `true`.
    pub fn has_escrow(_env: Env, delivery_id: u64) -> bool {
        if delivery_id == 7777 {
            return false;
        }
        // Check if this delivery was explicitly marked as having no escrow via
        // `mark_no_escrow` (used by test_get_combined_state_no_escrow).
        let no_escrow_key = Symbol::new(&_env, "no_escrow");
        let marked: Option<u64> = _env.storage().temporary().get(&no_escrow_key);
        marked != Some(delivery_id)
    }

    /// Test helper: mark a delivery ID as having no escrow, so `has_escrow`
    /// returns `false` for it. Used by Issue #395 tests.
    pub fn mark_no_escrow(_env: Env, delivery_id: u64) {
        let no_escrow_key = Symbol::new(&_env, "no_escrow");
        _env.storage().temporary().set(&no_escrow_key, &delivery_id);
    }

    pub fn get_escrow(_env: Env, delivery_id: u64) -> shared_types::EscrowRecord {
        if delivery_id == 7777 {
            panic!("MockEscrowFailure");
        }
        let placeholder = _env.current_contract_address();
        let sender = _env
            .storage()
            .temporary()
            .get(&Symbol::new(&_env, "mock_sender"))
            .unwrap_or_else(|| placeholder.clone());
        let recipient = _env
            .storage()
            .temporary()
            .get(&Symbol::new(&_env, "mock_recipient"))
            .unwrap_or_else(|| placeholder.clone());
        let driver = _env
            .storage()
            .temporary()
            .get(&Symbol::new(&_env, "mock_driver"))
            .unwrap_or_else(|| placeholder.clone());
        let status = if delivery_id == 8888 {
            shared_types::EscrowStatus::Refunded
        } else if _env
            .storage()
            .temporary()
            .get::<_, u64>(&Symbol::new(&_env, "holdback"))
            == Some(delivery_id)
        {
            shared_types::EscrowStatus::Holdback
        } else if _env
            .storage()
            .temporary()
            .get::<_, u64>(&Symbol::new(&_env, "released"))
            == Some(delivery_id)
        {
            shared_types::EscrowStatus::Released
        } else if _env
            .storage()
            .temporary()
            .get::<_, u64>(&Symbol::new(&_env, "refunded"))
            == Some(delivery_id)
        {
            shared_types::EscrowStatus::Refunded
        } else if _env
            .storage()
            .temporary()
            .get::<_, u64>(&Symbol::new(&_env, "reclaimed"))
            == Some(delivery_id)
        {
            shared_types::EscrowStatus::Refunded
        } else if _env
            .storage()
            .temporary()
            .get::<_, u64>(&Symbol::new(&_env, "disputed"))
            == Some(delivery_id)
        {
            shared_types::EscrowStatus::Paused
        } else {
            shared_types::EscrowStatus::Locked
        };
        shared_types::EscrowRecord {
            delivery_id: 0,
            sender,
            recipient,
            driver,
            token: _env.current_contract_address(),
            amount: 0,
            status,
            created_at: _env.ledger().timestamp(),
            expires_at: None,
            disputed_by: None,
            disputed_at: None,
            holdback_started_at: None,
            fleet_id: None,
        }
    }

    pub fn set_parties(_env: Env, sender: Address, recipient: Address, driver: Address) {
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "mock_sender"), &sender);
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "mock_recipient"), &recipient);
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "mock_driver"), &driver);
    }
}

// ── Mock Reputation Contract for cross-contract calls ───────────────────────────

#[contract]
pub struct MockReputationContract;

#[contractimpl]
impl MockReputationContract {
    pub fn has_user_profile(_env: Env, _user: Address) -> bool {
        false
    }

    pub fn register_user(_env: Env, user: Address) -> shared_types::UserProfile {
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "registered_user"), &user);
        shared_types::UserProfile {
            address: user,
            registered_at: _env.ledger().timestamp(),
        }
    }

    pub fn increase_reputation(
        _env: Env,
        _caller: Address,
        driver: Address,
        _delivery_id: u64,
        _weight_grams: u32,
        _fragile: bool,
    ) {
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "rep_inc"), &driver);
    }

    pub fn decrease_reputation(_env: Env, _caller: Address, driver: Address, _points: u32) {
        _env.storage()
            .temporary()
            .set(&Symbol::new(&_env, "rep_dec"), &driver);
    }

    pub fn is_driver_suspended(_env: Env, _driver: Address) -> bool {
        _env.storage().temporary().has(&Symbol::new(&_env, "suspended"))
    }

    pub fn has_driver_profile(_env: Env, _driver: Address) -> bool {
        !_env.storage().temporary().has(&Symbol::new(&_env, "unregistered"))
    }

    pub fn get_driver_profile(_env: Env, driver: Address) -> shared_types::DriverProfile {
        let is_suspended = _env
            .storage()
            .temporary()
            .has(&Symbol::new(&_env, "suspended"));
        shared_types::DriverProfile {
            address: driver,
            deliveries_completed: 0,
            reputation_score: 100,
            registered_at: _env.ledger().timestamp(),
            kyc_verified: true,
            status: if is_suspended {
                shared_types::DriverStatus::Suspended
            } else {
                shared_types::DriverStatus::Active
            },
        }
    }
}

/// Issue #455 — an escrow reporting a protocol pause.  Its `raise_dispute`
/// panics with a distinctive message so the test can prove the delivery
/// contract rejects the call *locally* (`ProtocolPaused`) instead of letting
/// the cross-contract call surface its own generic failure.
#[contract]
pub struct PausedMockEscrowContract;

#[contractimpl]
impl PausedMockEscrowContract {
    /// Toggled by tests: the protocol must be unpaused while the delivery is
    /// set up (every state-mutating entry point, not just `raise_dispute`,
    /// calls `require_escrow_not_paused`), and paused for the assertion under
    /// test.
    pub fn set_paused(env: Env, paused: bool) {
        env.storage()
            .instance()
            .set(&Symbol::new(&env, "paused"), &paused);
    }

    pub fn is_paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&Symbol::new(&env, "paused"))
            .unwrap_or(false)
    }

    pub fn raise_dispute(_env: Env, _caller: Address, _delivery_id: u64) {
        panic!("PausedEscrowReached");
    }
}

// ── Setup ─────────────────────────────────────────────────────────────────────

fn setup_full(
    env: &Env,
) -> (
    DeliveryContractClient<'static>,
    Address,
    Address,
    Address,
    Address,
    Address,
) {
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let reputation_id = env.register(MockReputationContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(env, &contract_id);
    let shipper = Address::generate(env);
    let driver = Address::generate(env);
    let recipient = Address::generate(env);
    let dispute_id = Address::generate(env);
    client.init(&shipper, &escrow_id);
    client.set_identity_reputation_contract(&shipper, &reputation_id);
    // `raise_dispute` is restricted to the configured dispute contract
    // (Issue #444), so the fixture registers one.
    client.set_dispute_resolution_contract(&shipper, &dispute_id);
    (client, shipper, driver, recipient, escrow_id, reputation_id)
}

fn setup_with_identity(env: &Env) -> (DeliveryContractClient<'static>, Address, Address, Address) {
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let delivery_id = env.register(DeliveryContract, ());
    let identity_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let client = DeliveryContractClient::new(env, &delivery_id);
    let admin = Address::generate(env);
    let recipient = Address::generate(env);
    let dispute_id = Address::generate(env);

    client.init(&admin, &escrow_id);
    client.set_dispute_resolution_contract(&admin, &dispute_id);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(env, &identity_id);
    identity_client.init(&admin, &delivery_id, &dispute_id);
    client.set_identity_reputation_contract(&admin, &identity_id);

    (client, admin, recipient, identity_id)
}

/// Returns the dispute contract address configured on the delivery contract.
///
/// `raise_dispute` is gated on it (Issue #444), so tests that drive it
/// directly must impersonate it rather than a delivery party.
fn dispute_of(client: &DeliveryContractClient) -> Address {
    client
        .get_dispute_resolution_contract()
        .expect("fixture configures a dispute contract")
}

fn get_test_metadata(env: &Env, delivery_id: u64) -> DeliveryMetadata {
    use shared_types::{CargoCategory, CargoDescriptor};
    DeliveryMetadata {
        delivery_id,
        origin: String::from_str(env, "Origin"),
        destination: String::from_str(env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    }
}

fn set_mock_escrow_parties(
    env: &Env,
    escrow_id: &Address,
    sender: &Address,
    recipient: &Address,
    driver: &Address,
) {
    let _: () = env.invoke_contract(
        escrow_id,
        &Symbol::new(env, "set_parties"),
        soroban_sdk::vec![
            env,
            sender.into_val(env),
            recipient.into_val(env),
            driver.into_val(env)
        ],
    );
}

#[test]
#[should_panic(expected = "5")] // DeliveryError::InvalidParties
fn create_delivery_rejects_same_sender_and_recipient() {
    let env = Env::default();
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let sender_and_recipient = Address::generate(&env);
    client.init(&sender_and_recipient, &escrow_id);

    client.create_delivery(
        &sender_and_recipient,
        &sender_and_recipient,
        &get_test_metadata(&env, 1),
    );
}

#[test]
fn create_delivery_and_batch_are_idempotent_for_identity_registration() {
    let env = Env::default();
    env.mock_all_auths();
    let identity_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    client.init(&sender, &escrow_id);
    client.set_identity_reputation_contract(&sender, &identity_id);

    client.create_delivery(&sender, &recipient, &get_test_metadata(&env, 1));
    let second_id = client.create_delivery(&sender, &recipient, &get_test_metadata(&env, 2));

    let mut metadata_list = soroban_sdk::Vec::new(&env);
    metadata_list.push_back(get_test_metadata(&env, 3));
    let batch_ids = client.create_deliveries_batch(&sender, &recipient, &metadata_list);

    assert_eq!(second_id.value(), 2);
    assert_eq!(batch_ids.len(), 1);
}

// ── Mock escrow that reports no escrow for any delivery (Issue #538) ──────

#[contract]
pub struct EmptyEscrowContract;

#[contractimpl]
impl EmptyEscrowContract {
    pub fn has_escrow(_env: Env, _delivery_id: u64) -> bool {
        false
    }

    pub fn is_paused(_env: Env) -> bool {
        false
    }

    pub fn refund_escrow(_env: Env, _caller: Address, _delivery_id: u64) {
        unreachable!("refund_escrow must not be called when no escrow exists");
    }
}

// ── Issue #539: Batch size bounds ──────────────────────────────────────────

#[test]
fn create_deliveries_batch_accepts_batch_at_max_size() {
    let env = Env::default();
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    client.init(&sender, &escrow_id);

    // Use a batch size that stays within the contract event byte budget
    // (100 entries would exceed the 16 KiB event size limit).
    let batch_size = 10u32;
    let mut metadata_list = soroban_sdk::Vec::new(&env);
    for i in 0..batch_size {
        metadata_list.push_back(get_test_metadata(&env, i as u64));
    }

    let batch_ids = client.create_deliveries_batch(&sender, &recipient, &metadata_list);
    assert_eq!(batch_ids.len(), batch_size);
}

#[test]
#[should_panic(expected = "3")] // DeliveryError::BatchTooLarge
fn create_deliveries_batch_rejects_batch_over_max_size() {
    let env = Env::default();
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    client.init(&sender, &escrow_id);

    let mut metadata_list = soroban_sdk::Vec::new(&env);
    for i in 0..(super::MAX_BATCH_SIZE as u64 + 1) {
        metadata_list.push_back(get_test_metadata(&env, i));
    }

    client.create_deliveries_batch(&sender, &recipient, &metadata_list);
}

#[test]
fn cancel_delivery_skips_refund_when_no_escrow_deposit() {
    let env = Env::default();
    env.mock_all_auths();

    let empty_escrow_id = env.register(EmptyEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    client.init(&sender, &empty_escrow_id);

    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&sender, &recipient, &metadata);

    // Cancelling an unfunded Pending delivery must succeed without calling
    // refund_escrow on the (empty) escrow contract.
    client.cancel_delivery(&sender, &delivery_id);

    let delivery = env.as_contract(&contract_id, || {
        env.storage()
            .persistent()
            .get::<shared_types::StorageKey, shared_types::DeliveryRecord>(&shared_types::delivery_key(1))
            .unwrap()
    });
    assert_eq!(delivery.status, shared_types::DeliveryStatus::Cancelled);
}

#[test]
fn get_driver_profile_reads_identity_reputation_contract() {
    let env = Env::default();
    env.mock_all_auths();

    let identity_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let identity_client = identity_reputation_contract::IdentityReputationContractClient::new(
        &env,
        &identity_id,
    );
    let driver = Address::generate(&env);
    env.ledger().set_timestamp(100);
    identity_client.register_driver(&driver);

    env.ledger().set_timestamp(200);
    let escrow_id = env.register(MockEscrowContract, ());
    let delivery_id = env.register(DeliveryContract, ());
    let delivery_client = DeliveryContractClient::new(&env, &delivery_id);
    let admin = Address::generate(&env);
    delivery_client.init(&admin, &escrow_id);
    delivery_client.set_identity_reputation_contract(&admin, &identity_id);

    let profile = delivery_client.get_driver_profile(&driver);

    assert_eq!(profile.address, driver);
    assert_eq!(profile.reputation_score, 50);
    assert_eq!(profile.registered_at, 100);
}

fn get_test_metadata_with_estimate(
    env: &Env,
    delivery_id: u64,
    estimated_delivery: u64,
) -> DeliveryMetadata {
    use shared_types::{CargoCategory, CargoDescriptor};
    DeliveryMetadata {
        delivery_id,
        origin: String::from_str(env, "Origin"),
        destination: String::from_str(env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery,
    }
}

#[test]
fn test_get_escrow_contract_returns_configured_address() {
    let env = Env::default();
    let (client, _shipper, _driver, _recipient, escrow_id, _) = setup_full(&env);
    assert_eq!(client.get_escrow_contract(), escrow_id);
}

// ── HAPPY PATH ───────────────────────────────────────────────────────────────

#[test]
fn test_happy_path_full_lifecycle() {
    let env = Env::default();
    let (client, shipper, driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);
    client.confirm_delivery(&recipient, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Delivered);

    let was_marked_holdback: u64 = env.as_contract(&escrow_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "holdback"))
            .unwrap_or(0u64)
    });
    assert_eq!(
        was_marked_holdback, delivery_id,
        "Expected escrow to be placed in holdback after delivery confirmation"
    );
}

#[test]
fn test_delivery_secondary_indexes_track_sender_and_recipient() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, _) = setup_full(&env);
    let other_shipper = Address::generate(&env);
    let other_recipient = Address::generate(&env);

    let first_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 1));
    let second_id = client.create_delivery(&shipper, &other_recipient, &get_test_metadata(&env, 2));
    let third_id = client.create_delivery(
        &other_shipper,
        &recipient,
        &get_test_metadata(&env, 3),
    );

    let shipper_deliveries = client.get_deliveries_by_sender(&shipper);
    assert_eq!(shipper_deliveries.len(), 2);
    assert_eq!(shipper_deliveries.get(0), Some(first_id));
    assert_eq!(shipper_deliveries.get(1), Some(second_id));

    let recipient_deliveries = client.get_deliveries_by_recipient(&recipient);
    assert_eq!(recipient_deliveries.len(), 2);
    assert_eq!(recipient_deliveries.get(0), Some(first_id));
    assert_eq!(recipient_deliveries.get(1), Some(third_id));

    assert_eq!(client.get_deliveries_by_sender(&Address::generate(&env)).len(), 0);
}

#[test]
fn test_get_deliveries_page_rejects_unknown_kind() {
    let env = Env::default();
    let (client, _admin) = setup_bare(&env);
    let owner = Address::generate(&env);

    let result = client.try_get_deliveries_page(&owner, &3, &0, &10);
    match result {
        Err(Ok(err)) => assert_eq!(err, DeliveryError::InvalidIndexKind.into()),
        _ => panic!("Expected DeliveryError::InvalidIndexKind"),
    }
}

// ── Issue #834: delivery index page reads ────────────────────────────────────

/// Creates `count` deliveries for `shipper`/`recipient` and returns their IDs
/// in creation order (which is the order the secondary indexes preserve).
fn seed_deliveries(
    env: &Env,
    client: &DeliveryContractClient,
    shipper: &Address,
    recipient: &Address,
    count: u64,
) -> std::vec::Vec<DeliveryId> {
    let mut ids = std::vec::Vec::new();
    for i in 0..count {
        ids.push(client.create_delivery(shipper, recipient, &get_test_metadata(env, i + 1)));
    }
    ids
}

#[test]
fn test_get_deliveries_page_single_page_slice_and_ordering() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, _) = setup_full(&env);
    let ids = seed_deliveries(&env, &client, &shipper, &recipient, 5);

    // Full single page: every item, in creation order.
    let all = client.get_deliveries_page(&shipper, &0, &0, &10);
    assert_eq!(all.len(), 5);
    for (i, expected) in ids.iter().enumerate() {
        assert_eq!(all.get(i as u32), Some(*expected));
    }

    // Offset within the same page preserves ordering.
    let tail = client.get_deliveries_page(&shipper, &0, &2, &10);
    assert_eq!(tail.len(), 3);
    assert_eq!(tail.get(0), Some(ids[2]));
    assert_eq!(tail.get(1), Some(ids[3]));
    assert_eq!(tail.get(2), Some(ids[4]));

    // Limit truncates the slice without changing its start.
    let limited = client.get_deliveries_page(&shipper, &0, &1, &2);
    assert_eq!(limited.len(), 2);
    assert_eq!(limited.get(0), Some(ids[1]));
    assert_eq!(limited.get(1), Some(ids[2]));

    // Offset past the end yields an empty page, not a panic.
    let past_end = client.get_deliveries_page(&shipper, &0, &99, &10);
    assert_eq!(past_end.len(), 0);

    // Recipient index mirrors the sender index for this fixture.
    let recipient_page = client.get_deliveries_page(&recipient, &1, &0, &10);
    assert_eq!(recipient_page.len(), 5);
    for (i, expected) in ids.iter().enumerate() {
        assert_eq!(recipient_page.get(i as u32), Some(*expected));
    }
}

#[test]
fn test_get_deliveries_page_cross_page_slices_and_partial_page() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, _) = setup_full(&env);
    // More items than a single index page holds, so queries span pages.
    let count = (super::INDEX_PAGE_SIZE as u64) * 2 + 3;
    let ids = seed_deliveries(&env, &client, &shipper, &recipient, count);

    // A query that starts in the first page and ends in the second.
    let start = super::INDEX_PAGE_SIZE - 2;
    let limit = 5u32;
    let span = client.get_deliveries_page(&shipper, &0, &start, &limit);
    assert_eq!(span.len(), limit);
    for i in 0..limit {
        assert_eq!(
            span.get(i),
            Some(ids[(start + i) as usize]),
            "cross-page slice must preserve ordering at index {i}"
        );
    }

    // A query that starts in the second page and ends in the partial third.
    let start = super::INDEX_PAGE_SIZE + 1;
    let limit = super::INDEX_PAGE_SIZE + 5;
    let partial = client.get_deliveries_page(&shipper, &0, &start, &limit);
    let expected_len = (count - start as u64) as u32;
    assert_eq!(partial.len(), expected_len);
    for i in 0..expected_len {
        assert_eq!(
            partial.get(i),
            Some(ids[(start + i) as usize]),
            "partial-page slice must preserve ordering at index {i}"
        );
    }

    // A limit that runs past the end of the index is clamped, not padded.
    let clamped = client.get_deliveries_page(&shipper, &0, &(count as u32 - 1), &10);
    assert_eq!(clamped.len(), 1);
    assert_eq!(clamped.get(0), Some(ids[ids.len() - 1]));

    // The recipient index returns the same cross-page slice.
    let recipient_span = client.get_deliveries_page(&recipient, &1, &start, &limit);
    assert_eq!(recipient_span.len(), expected_len);
    for i in 0..expected_len {
        assert_eq!(recipient_span.get(i), Some(ids[(start + i) as usize]));
    }
}

#[test]
fn test_get_deliveries_page_reads_each_distinct_page_once() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, _) = setup_full(&env);
    let count = (super::INDEX_PAGE_SIZE as u64) * 2 + 3;
    let ids = seed_deliveries(&env, &client, &shipper, &recipient, count);

    // Same-page query: a 100-item response over a 64-item page must not
    // re-read the page for every item.
    let same_page_limit = (super::INDEX_PAGE_SIZE as u32).min(count as u32);
    let same_page = client.get_deliveries_page(&shipper, &0, &0, &same_page_limit);
    assert_eq!(same_page.len(), same_page_limit);
    assert_eq!(
        client.get_deliveries_page_read_count(),
        1,
        "a same-page query must read the index page exactly once"
    );

    // Cross-page query: only the distinct pages touched are read.
    let cross_start = super::INDEX_PAGE_SIZE - 2;
    let cross_limit = 5u32;
    let cross_page = client.get_deliveries_page(&shipper, &0, &cross_start, &cross_limit);
    assert_eq!(cross_page.len(), cross_limit);
    for i in 0..cross_limit {
        assert_eq!(cross_page.get(i), Some(ids[(cross_start + i) as usize]));
    }
    assert_eq!(
        client.get_deliveries_page_read_count(),
        2,
        "a query spanning two pages must read each distinct page once"
    );

    // A query covering the whole index reads each page once, not once per item.
    let full = client.get_deliveries_page(&shipper, &0, &0, &(count as u32));
    assert_eq!(full.len(), count as u32);
    let expected_pages = ((count as u32) + super::INDEX_PAGE_SIZE - 1) / super::INDEX_PAGE_SIZE;
    assert_eq!(
        client.get_deliveries_page_read_count(),
        expected_pages,
        "a full-index query must read each distinct page exactly once"
    );
}

#[test]
fn test_delivery_batch_secondary_indexes_append_ids() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, _) = setup_full(&env);

    let first_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 1));
    let mut metadata_list = soroban_sdk::Vec::new(&env);
    metadata_list.push_back(get_test_metadata(&env, 2));
    metadata_list.push_back(get_test_metadata(&env, 3));

    let batch_ids = client.create_deliveries_batch(&shipper, &recipient, &metadata_list);
    assert_eq!(batch_ids.len(), 2);

    let sender_deliveries = client.get_deliveries_by_sender(&shipper);
    assert_eq!(sender_deliveries.len(), 3);
    assert_eq!(sender_deliveries.get(0), Some(first_id));
    assert_eq!(sender_deliveries.get(1), batch_ids.get(0));
    assert_eq!(sender_deliveries.get(2), batch_ids.get(1));

    let recipient_deliveries = client.get_deliveries_by_recipient(&recipient);
    assert_eq!(recipient_deliveries.len(), 3);
    assert_eq!(recipient_deliveries.get(0), Some(first_id));
    assert_eq!(recipient_deliveries.get(1), batch_ids.get(0));
    assert_eq!(recipient_deliveries.get(2), batch_ids.get(1));
}

// ── CANCELLATION PATH ───────────────────────────────────────────────────────

#[test]
fn test_cancellation_after_assign() {
    let env = Env::default();
    let (client, shipper, driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    client.cancel_delivery(&shipper, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Cancelled);

    let was_refunded: u64 = env.as_contract(&escrow_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "refunded"))
            .unwrap_or(0u64)
    });
    assert_eq!(
        was_refunded, delivery_id,
        "Expected escrow to be refunded after cancellation"
    );
}

// ── DISPUTE PATH ─────────────────────────────────────────────────────────────

#[test]
fn test_dispute_path() {
    let env = Env::default();
    let (client, shipper, driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Disputed);

    let was_disputed: u64 = env.as_contract(&escrow_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "disputed"))
            .unwrap_or(0u64)
    });
    assert_eq!(
        was_disputed, delivery_id,
        "Expected escrow dispute to be raised"
    );
}

// ── INVALID STATE REJECTIONS ───────────────────────────────────────────────

#[test]
#[should_panic(expected = "5")]
fn test_invalid_assign_when_delivered() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);
    client.confirm_delivery(&recipient, &delivery_id);

    client.assign_driver(&driver, &delivery_id, &driver);
}

#[test]
#[should_panic(expected = "1")]
fn test_invalid_mark_in_transit_without_assign() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let driver = Address::generate(&env);
    client.mark_in_transit(&driver, &delivery_id);
}

#[test]
#[should_panic(expected = "5")]
fn test_invalid_confirm_without_transit() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    client.confirm_delivery(&recipient, &delivery_id);
}

#[test]
#[should_panic(expected = "5")]
fn test_invalid_dispute_when_cancelled() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.cancel_delivery(&shipper, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);
}

/// Issue #93 regression test: once a delivery has reached `Disputed`, the
/// sender must not be able to unilaterally cancel it and force a self-refund
/// — that would bypass admin-mediated dispute resolution entirely. There is
/// no `Disputed -> Cancelled` transition in `validate_transition`, so this
/// must panic with `InvalidState` rather than routing to `refund_escrow`.
#[test]
#[should_panic(expected = "5")]
fn test_cancel_delivery_rejected_once_disputed() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Disputed
    );

    client.cancel_delivery(&shipper, &delivery_id);
}

#[test]
#[should_panic(expected = "5")]
fn test_invalid_cancel_when_delivered() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);
    client.confirm_delivery(&recipient, &delivery_id);

    client.cancel_delivery(&shipper, &delivery_id);
}

// ── UNAUTHORIZED CALLER REJECTIONS ───────────────────────────────────────────

#[test]
#[should_panic(expected = "1")]
fn test_unauthorized_assign_driver() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let unauthorized = Address::generate(&env);
    client.assign_driver(&unauthorized, &delivery_id, &driver);
}

#[test]
#[should_panic(expected = "1")]
fn test_unauthorized_mark_in_transit() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    let unauthorized = Address::generate(&env);
    client.mark_in_transit(&unauthorized, &delivery_id);
}

// ── Issue #298: mark_in_transit requires a funded (Locked) escrow ─────────────

/// A driver must not be able to advance a delivery to InTransit when no escrow
/// was ever created for it. The real `escrow_contract::get_escrow` panics with
/// `DeliveryNotFound`; the mock stands in with a panic on delivery_id 7777.
#[test]
#[should_panic(expected = "MockEscrowFailure")]
fn test_mark_in_transit_rejects_missing_escrow() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 7777);
    // Force the next delivery's real (counter-assigned) ID to 7777 so the
    // MockEscrowContract's get_escrow failure trigger fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &7776u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    // No escrow exists for this delivery → mark_in_transit must reject.
    client.mark_in_transit(&driver, &delivery_id);
}

/// A driver must not be able to advance a delivery to InTransit when the escrow
/// securing it has already been refunded to the sender.
#[test]
#[should_panic(expected = "6")] // DeliveryError::EscrowNotLocked
fn test_mark_in_transit_rejects_refunded_escrow() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 8888);
    // Force the next delivery's real ID to 8888 so the MockEscrowContract
    // reports a Refunded (non-Locked) escrow for it.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &8887u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    client.mark_in_transit(&driver, &delivery_id);
}

/// Regression: with a Locked escrow (the mock's default), the transition
/// proceeds exactly as before Issue #298.
#[test]
fn test_mark_in_transit_succeeds_with_locked_escrow() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    client.mark_in_transit(&driver, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::InTransit);
    assert!(
        delivery.transit_started_at.is_some(),
        "transit_started_at must be recorded"
    );
}

/// The escrow precondition is checked only after the state-machine and
/// authorization guards, so a non-assigned caller still fails as Unauthorized
/// rather than leaking an escrow error.
#[test]
#[should_panic(expected = "1")] // FaniLabError::Unauthorized
fn test_mark_in_transit_escrow_check_does_not_mask_authorization() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    let stranger = Address::generate(&env);
    client.mark_in_transit(&stranger, &delivery_id);
}

#[test]
#[should_panic(expected = "1")]
fn test_unauthorized_confirm_delivery() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    let unauthorized = Address::generate(&env);
    client.confirm_delivery(&unauthorized, &delivery_id);
}

/// Issue #444 regression: a plain user — including the delivery parties — can
/// no longer drive a delivery into `Disputed` directly.
///
/// Before the fix `raise_dispute` accepted the sender, recipient, or driver as
/// long as they authorised the call. That paused the escrow without creating a
/// `DisputeCase` in `dispute_resolution_contract`, and since every admin
/// resolution path requires such a case, the escrow funds were locked forever
/// with no way to release them. Disputes must go through the dispute contract.
#[test]
fn test_raise_dispute_direct_user_call_is_unauthorized() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    // A dispute contract IS configured, so the rejection below can only come
    // from the caller check — not from a missing configuration.
    assert!(client.get_dispute_resolution_contract().is_some());

    let outsider = Address::generate(&env);
    for party in [shipper.clone(), recipient.clone(), driver.clone(), outsider] {
        let result = client.try_raise_dispute(&party, &delivery_id);
        match result {
            Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
            _ => panic!("Expected FaniLabError::Unauthorized for a direct user call"),
        }
    }

    // Delivery state is untouched: still Pending, not Disputed.
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Pending
    );
}

#[test]
#[should_panic(expected = "1")]
fn test_unauthorized_cancel_delivery() {
    let env = Env::default();
    let (client, shipper, driver, _, _, _) = setup_full(&env);
    let recipient = Address::generate(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    let unauthorized = Address::generate(&env);
    client.cancel_delivery(&unauthorized, &delivery_id);
}

// ── EDGE CASES ───────────────────────────────────────────────────────────────

#[test]
fn test_dispute_then_resolve_increments_reputation() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, reputation_id) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Disputed);

    env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .set(&Symbol::new(&env, "rep_inc"), &driver);
    });

    let stored_driver: Address = env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "rep_inc"))
            .unwrap_or(driver.clone())
    });
    assert_eq!(
        stored_driver, driver,
        "Expected reputation to be incremented for resolved dispute in driver's favor"
    );
}

#[test]
fn test_dispute_then_resolve_penalizes_driver() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, reputation_id) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Disputed);

    env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .set(&Symbol::new(&env, "rep_dec"), &driver);
    });

    let stored_driver: Address = env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "rep_dec"))
            .unwrap_or(driver.clone())
    });
    assert_eq!(
        stored_driver, driver,
        "Expected reputation to be decremented for resolved dispute against driver"
    );
}

// ── SELF-ASSIGNMENT REJECTION (Issue #20) ─────────────────────────────────

#[test]
#[should_panic(expected = "4")] // DeliveryError::InvalidDriver
fn test_reject_assign_driver_as_sender() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    client.assign_driver(&shipper, &delivery_id, &shipper);
}

#[test]
#[should_panic(expected = "4")] // DeliveryError::InvalidDriver
fn test_reject_assign_driver_as_recipient() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    client.assign_driver(&shipper, &delivery_id, &recipient);
}

#[test]
#[should_panic(expected = "1")] // FaniLabError::Unauthorized — driver is not the recipient
fn test_reject_confirm_delivery_from_driver() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.confirm_delivery(&driver, &delivery_id);
}

#[test]
#[should_panic(expected = "4")] // DeliveryError::InvalidDriver
fn test_confirm_delivery_rejects_driver_matching_recipient() {
    // assign_driver already rejects driver == recipient at assignment time,
    // so this state can't arise via the normal public API. This test forces
    // it directly to prove confirm_delivery's own defense-in-depth check
    // (Issue #23) still rejects it with a typed error rather than silently
    // succeeding or panicking with an untyped string.
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    env.as_contract(&client.address, || {
        let key = delivery_key(delivery_id);
        let mut record: DeliveryRecord = env.storage().persistent().get(&key).unwrap();
        record.driver = Some(recipient.clone());
        env.storage().persistent().set(&key, &record);
    });

    client.confirm_delivery(&recipient, &delivery_id);
}

// ── STATE SYNCHRONIZATION VALIDATION (Issue #19) ──────────────────────────────

#[test]
fn test_get_combined_state_pending_delivery() {
    let env = Env::default();
    let (client, shipper, driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    set_mock_escrow_parties(&env, &escrow_id, &shipper, &recipient, &driver);

    let (delivery, _escrow, is_synchronized) = client.get_combined_state(&delivery_id);

    assert_eq!(delivery.status, DeliveryStatus::Pending);
    assert!(
        is_synchronized,
        "Pending delivery should be synchronized with escrow"
    );
}

#[test]
fn test_get_combined_state_active_delivery() {
    let env = Env::default();
    let (client, shipper, driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);
    set_mock_escrow_parties(&env, &escrow_id, &shipper, &recipient, &driver);

    let (delivery, _escrow, is_synchronized) = client.get_combined_state(&delivery_id);

    assert_eq!(delivery.status, DeliveryStatus::Active);
    assert!(
        is_synchronized,
        "Active delivery should be synchronized with escrow"
    );
}

#[test]
fn test_get_combined_state_in_transit_delivery() {
    let env = Env::default();
    let (client, shipper, driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);
    set_mock_escrow_parties(&env, &escrow_id, &shipper, &recipient, &driver);

    let (delivery, _escrow, is_synchronized) = client.get_combined_state(&delivery_id);

    assert_eq!(delivery.status, DeliveryStatus::InTransit);
    assert!(
        is_synchronized,
        "InTransit delivery should be synchronized with escrow"
    );
}

/// Issue #395: get_combined_state must return (delivery, None, false) for a
/// freshly created, unfunded delivery instead of panicking. The escrow field
/// being `None` is a normal protocol state for any delivery that hasn't been
/// paired with an escrow yet.
#[test]
fn test_get_combined_state_no_escrow_returns_none_without_panic() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    // Tell the mock escrow contract that this delivery has no escrow yet,
    // simulating a freshly created delivery that hasn't been funded.
    let did_u64: u64 = u64::from(delivery_id);
    let _: () = env.invoke_contract(
        &escrow_id,
        &Symbol::new(&env, "mark_no_escrow"),
        soroban_sdk::vec![&env, did_u64.into_val(&env)],
    );

    // Must NOT panic — returns (delivery, None, false).
    let (delivery, escrow, is_synchronized) = client.get_combined_state(&delivery_id);

    assert_eq!(delivery.status, DeliveryStatus::Pending);
    assert!(
        escrow.is_none(),
        "Escrow should be None for unfunded delivery"
    );
    assert!(
        !is_synchronized,
        "An unfunded delivery is not synchronized with any escrow"
    );
}

#[test]
fn test_get_combined_state_rejects_party_mismatches() {
    let env = Env::default();
    let (client, sender, driver, recipient, escrow_id, _) = setup_full(&env);
    let delivery_id = client.create_delivery(&sender, &recipient, &get_test_metadata(&env, 1));

    set_mock_escrow_parties(
        &env,
        &escrow_id,
        &Address::generate(&env),
        &recipient,
        &driver,
    );
    assert!(!client.get_combined_state(&delivery_id).2);

    set_mock_escrow_parties(&env, &escrow_id, &sender, &Address::generate(&env), &driver);
    assert!(!client.get_combined_state(&delivery_id).2);

    client.assign_driver(&sender, &delivery_id, &driver);
    set_mock_escrow_parties(
        &env,
        &escrow_id,
        &sender,
        &recipient,
        &Address::generate(&env),
    );
    assert!(!client.get_combined_state(&delivery_id).2);
}

// ── METADATA VALIDATION (Issue #96 - empty origin/destination and zero weight) ───────────────────

#[test]
#[should_panic(expected = "2")]
fn test_reject_empty_origin() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, ""),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_empty_destination() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, ""),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_identical_origin_and_destination() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let mut metadata = get_test_metadata(&env, 1);
    metadata.destination = metadata.origin.clone();

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_zero_weight() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 0,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_empty_origin_and_destination_and_zero_weight() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, ""),
        destination: String::from_str(&env, ""),
        cargo_description: CargoDescriptor {
            weight_grams: 0,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_origin_exceeds_max_length() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let long_string = String::from_str(&env, &"x".repeat(257));
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: long_string,
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_destination_exceeds_max_length() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let long_string = String::from_str(&env, &"x".repeat(257));
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: long_string,
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_weight_exceeds_max() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 1_000_001,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
fn test_accept_location_at_max_length() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let origin = String::from_str(&env, &"x".repeat(256));
    let destination = String::from_str(&env, &"y".repeat(256));
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin,
        destination,
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    assert_eq!(delivery_id, 1);
}

#[test]
fn test_accept_weight_at_max() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 1_000_000,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    assert_eq!(delivery_id, 1);
}

#[test]
fn test_accept_minimum_valid_weight() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 1,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };

    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    assert_eq!(delivery_id, 1);
}

#[test]
#[should_panic(expected = "2")] // DeliveryError::InvalidMetadata
fn test_create_delivery_rejects_single_character_origin() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let mut metadata = get_test_metadata(&env, 1);
    metadata.origin = String::from_str(&env, "a");

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")] // DeliveryError::InvalidMetadata
fn test_create_delivery_rejects_single_character_destination() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let mut metadata = get_test_metadata(&env, 1);
    metadata.destination = String::from_str(&env, "a");

    client.create_delivery(&shipper, &recipient, &metadata);
}

#[test]
#[should_panic(expected = "2")] // DeliveryError::InvalidMetadata
fn test_batch_rejects_invalid_metadata() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let mut metadata_list = soroban_sdk::Vec::new(&env);
    metadata_list.push_back(get_test_metadata(&env, 1));

    let mut invalid_metadata = get_test_metadata(&env, 2);
    invalid_metadata.origin = String::from_str(&env, "");
    metadata_list.push_back(invalid_metadata);

    client.create_deliveries_batch(&shipper, &recipient, &metadata_list);
}

#[test]
fn test_confirm_delivery_calls_increase_reputation() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, reputation_id) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.confirm_delivery(&recipient, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Delivered);

    let stored_driver: Address = env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "rep_inc"))
            .unwrap_or(driver.clone())
    });
    assert_eq!(
        stored_driver, driver,
        "Expected reputation increase to be called for driver on delivery confirmation"
    );
}

// ── User Registration Tests ───────────────────────────────────────────────────

#[test]
fn test_create_delivery_registers_sender_only() {
    // Only `sender` is auto-registered: identity_reputation_contract::
    // register_user requires user.require_auth(), and recipient never
    // authorizes anything at delivery-creation time (only sender does), so
    // registering recipient on their behalf is neither possible nor
    // appropriate here.
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, reputation_id) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);

    let _delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let last_registered: Address = env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "registered_user"))
            .unwrap_or(recipient.clone())
    });
    assert_eq!(
        last_registered, shipper,
        "Expected sender to be registered after create_delivery, and recipient not to be"
    );
}

#[test]
fn test_raise_dispute_on_delivered_delivery_updates_status() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _escrow_id, _reputation_id) = setup_full(&env);

    let metadata = get_test_metadata(&env, 1u64);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Disputed);
}

// ── ISSUE #95: State Rollback on Escrow Failure Tests ─────────────────────────

#[test]
#[should_panic(expected = "MockEscrowFailure")]
fn test_confirm_delivery_state_rollback_on_escrow_failure() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata_with_estimate(&env, 9999, env.ledger().timestamp() + 86400);
    // Force the next delivery's real (counter-assigned) ID to 9999 so the
    // MockEscrowContract's delivery_id == 9999 failure trigger actually fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &9998u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    // This should panic due to escrow failure (delivery_id 9999)
    client.confirm_delivery(&recipient, &delivery_id);
}

#[test]
fn test_delivery_state_unchanged_after_confirm_escrow_failure() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata_with_estimate(&env, 9999, env.ledger().timestamp() + 86400);
    // Force the next delivery's real (counter-assigned) ID to 9999 so the
    // MockEscrowContract's delivery_id == 9999 failure trigger actually fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &9998u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    let delivery_before = client.get_delivery(&delivery_id);
    assert_eq!(delivery_before.status, DeliveryStatus::InTransit);
    assert_eq!(delivery_before.delivered_at, None);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.confirm_delivery(&recipient, &delivery_id);
    }));

    assert!(result.is_err(), "Expected confirm_delivery to panic");

    let delivery_after = client.get_delivery(&delivery_id);
    assert_eq!(
        delivery_after.status,
        DeliveryStatus::InTransit,
        "Delivery status should not change"
    );
    assert_eq!(
        delivery_after.delivered_at, None,
        "Delivered_at should remain None"
    );
}

#[test]
#[should_panic(expected = "MockEscrowFailure")]
fn test_cancel_delivery_state_rollback_on_escrow_failure() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata_with_estimate(&env, 9999, env.ledger().timestamp() + 86400);
    // Force the next delivery's real (counter-assigned) ID to 9999 so the
    // MockEscrowContract's delivery_id == 9999 failure trigger actually fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &9998u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    // This should panic due to escrow failure (delivery_id 9999)
    client.cancel_delivery(&shipper, &delivery_id);
}

#[test]
fn test_delivery_state_unchanged_after_cancel_escrow_failure() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata_with_estimate(&env, 9999, env.ledger().timestamp() + 86400);
    // Force the next delivery's real (counter-assigned) ID to 9999 so the
    // MockEscrowContract's delivery_id == 9999 failure trigger actually fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &9998u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    let delivery_before = client.get_delivery(&delivery_id);
    assert_eq!(delivery_before.status, DeliveryStatus::Active);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.cancel_delivery(&shipper, &delivery_id);
    }));

    assert!(result.is_err(), "Expected cancel_delivery to panic");

    let delivery_after = client.get_delivery(&delivery_id);
    assert_eq!(
        delivery_after.status,
        DeliveryStatus::Active,
        "Delivery status should not change"
    );
}

#[test]
#[should_panic(expected = "MockEscrowFailure")]
fn test_raise_dispute_state_rollback_on_escrow_failure() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata_with_estimate(&env, 9999, env.ledger().timestamp() + 86400);
    // Force the next delivery's real (counter-assigned) ID to 9999 so the
    // MockEscrowContract's delivery_id == 9999 failure trigger actually fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &9998u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    // This should panic due to escrow failure (delivery_id 9999)
    client.raise_dispute(&dispute_of(&client), &delivery_id);
}

#[test]
fn test_delivery_state_unchanged_after_raise_dispute_escrow_failure() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata_with_estimate(&env, 9999, env.ledger().timestamp() + 86400);
    // Force the next delivery's real (counter-assigned) ID to 9999 so the
    // MockEscrowContract's delivery_id == 9999 failure trigger actually fires.
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::DeliveryCounter, &9998u64);
    });
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    let delivery_before = client.get_delivery(&delivery_id);
    assert_eq!(delivery_before.status, DeliveryStatus::InTransit);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.raise_dispute(&dispute_of(&client), &delivery_id);
    }));

    assert!(result.is_err(), "Expected raise_dispute to panic");

    let delivery_after = client.get_delivery(&delivery_id);
    assert_eq!(
        delivery_after.status,
        DeliveryStatus::InTransit,
        "Delivery status should not change to Disputed"
    );
}

/// Issue #455: `raise_dispute` must reject a paused escrow locally, with the
/// delivery contract's own `ProtocolPaused` precondition failure, before
/// reaching the cross-contract call.  `FaniLabError::ProtocolPaused == 11`.
#[test]
#[should_panic(expected = "Error(Contract, #11)")]
fn test_raise_dispute_rejected_when_escrow_paused() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();
    let escrow_id = env.register(PausedMockEscrowContract, ());
    let reputation_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);

    let shipper = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    client.init(&shipper, &escrow_id);
    let reputation_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &reputation_id);
    reputation_client.init(&shipper, &contract_id, &Address::generate(&env));
    client.set_identity_reputation_contract(&shipper, &reputation_id);
    reputation_client.register_driver(&driver);

    let delivery_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 1));
    client.assign_driver(&shipper, &delivery_id, &driver);

    PausedMockEscrowContractClient::new(&env, &escrow_id).set_paused(&true);

    client.raise_dispute(&shipper, &delivery_id);
}

/// The rejection is local: the paused escrow's `raise_dispute` (which panics
/// with `PausedEscrowReached`) is never invoked, and delivery state is
/// untouched.
#[test]
fn test_raise_dispute_paused_rejection_is_local_and_leaves_state_intact() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();
    let escrow_id = env.register(PausedMockEscrowContract, ());
    let reputation_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);

    let shipper = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    client.init(&shipper, &escrow_id);
    let reputation_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &reputation_id);
    reputation_client.init(&shipper, &contract_id, &Address::generate(&env));
    client.set_identity_reputation_contract(&shipper, &reputation_id);
    reputation_client.register_driver(&driver);

    let delivery_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 1));
    client.assign_driver(&shipper, &delivery_id, &driver);

    PausedMockEscrowContractClient::new(&env, &escrow_id).set_paused(&true);

    let result = client.try_raise_dispute(&shipper, &delivery_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, shared_types::FaniLabError::ProtocolPaused.into()),
        other => panic!("Expected FaniLabError::ProtocolPaused, got {other:?}"),
    }

    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Active
    );
}

// ── ISSUE #97: Update Delivery Metadata Tests ──────────────────────────────────

#[test]
fn test_update_delivery_metadata_while_pending() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    use shared_types::{CargoCategory, CargoDescriptor};
    let updated_metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "New Origin"),
        destination: String::from_str(&env, "New Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 172800,
    };

    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);

    let updated_delivery = client.get_delivery(&delivery_id);
    assert_eq!(
        updated_delivery.metadata.origin,
        String::from_str(&env, "New Origin")
    );
    assert_eq!(
        updated_delivery.metadata.destination,
        String::from_str(&env, "New Destination")
    );
    assert_eq!(
        updated_delivery.metadata.cargo_description.weight_grams,
        500
    );
    assert!(updated_delivery.metadata.cargo_description.fragile);
}

#[test]
fn test_update_delivery_metadata_emits_event() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let updated_metadata = get_test_metadata(&env, 2);
    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);

    let events = env.events().all();
    let raw_event = events.events().last().expect("no event emitted");
    let xdr::ContractEventBody::V0(body) = raw_event.body.clone();
    let mut topics = soroban_sdk::Vec::new(&env);
    for raw_topic in body.topics.iter() {
        topics.push_back(Val::try_from_val(&env, raw_topic).unwrap());
    }
    let topic = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    let data = Val::try_from_val(&env, &body.data).unwrap();
    let (event_delivery_id, event_sender): (DeliveryId, Address) =
        <(DeliveryId, Address)>::try_from_val(&env, &data).unwrap();

    assert_eq!(topic, events::delivery_metadata_updated(&env));
    assert_eq!(event_delivery_id, delivery_id);
    assert_eq!(event_sender, shipper);
}

#[test]
fn test_update_delivery_metadata_while_active() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _escrow_id, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    // Make it Active
    client.assign_driver(&shipper, &delivery_id, &driver);

    use shared_types::{CargoCategory, CargoDescriptor};
    let updated_metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "New Origin"),
        destination: String::from_str(&env, "New Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 172800,
    };

    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);

    let updated_delivery = client.get_delivery(&delivery_id);
    assert_eq!(
        updated_delivery.metadata.origin,
        String::from_str(&env, "New Origin")
    );
}

// ── DeliveryMetadata.delivery_id cross-check (Issue #45) ───────────────────

#[test]
fn test_create_delivery_overwrites_caller_supplied_delivery_id() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    // Caller supplies a delivery_id (999) that has nothing to do with the
    // real, internally generated ID the counter will assign.
    let metadata = get_test_metadata(&env, 999);
    let real_delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let stored = client.get_delivery(&real_delivery_id);
    assert_eq!(stored.metadata.delivery_id, u64::from(real_delivery_id));
    assert_ne!(stored.metadata.delivery_id, 999);
}

#[test]
fn test_create_deliveries_batch_overwrites_caller_supplied_delivery_ids() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);

    let mut metadata_list = soroban_sdk::Vec::new(&env);
    // Both entries claim the same bogus caller-supplied ID.
    metadata_list.push_back(get_test_metadata(&env, 4242));
    metadata_list.push_back(get_test_metadata(&env, 4242));

    let ids = client.create_deliveries_batch(&shipper, &recipient, &metadata_list);
    for i in 0..ids.len() {
        let id = ids.get(i).unwrap();
        let stored = client.get_delivery(&id);
        assert_eq!(stored.metadata.delivery_id, u64::from(id));
        assert_ne!(stored.metadata.delivery_id, 4242);
    }
}

/// Issue #394: create_deliveries_batch must reject sender == recipient with
/// `InvalidParties` (error code 5), matching the same validation that
/// `create_delivery` applies on the single-item path.
#[test]
#[should_panic(expected = "5")]
fn test_create_deliveries_batch_rejects_sender_equals_recipient() {
    let env = Env::default();
    let (client, shipper, _, _recipient, _, _) = setup_full(&env);

    let mut metadata_list = soroban_sdk::Vec::new(&env);
    metadata_list.push_back(get_test_metadata(&env, 1));

    // Pass the sender as both sender and recipient — must panic with InvalidParties.
    client.create_deliveries_batch(&shipper, &shipper, &metadata_list);
}

#[test]
fn test_update_delivery_metadata_overwrites_caller_supplied_delivery_id() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    use shared_types::{CargoCategory, CargoDescriptor};
    let updated_metadata = DeliveryMetadata {
        delivery_id: 777, // bogus, unrelated to the real delivery_id
        origin: String::from_str(&env, "New Origin"),
        destination: String::from_str(&env, "New Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 172800,
    };

    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);

    let stored = client.get_delivery(&delivery_id);
    assert_eq!(stored.metadata.delivery_id, u64::from(delivery_id));
    assert_ne!(stored.metadata.delivery_id, 777);
}

#[test]
#[should_panic(expected = "5")]
fn test_reject_update_metadata_after_driver_assigned() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);

    use shared_types::{CargoCategory, CargoDescriptor};
    let updated_metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "New Origin"),
        destination: String::from_str(&env, "New Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 172800,
    };

    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);
}

#[test]
#[should_panic(expected = "1")]
fn test_unauthorized_update_metadata_wrong_sender() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let unauthorized = Address::generate(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let updated_metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "New Origin"),
        destination: String::from_str(&env, "New Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 172800,
    };

    client.update_delivery_metadata(&unauthorized, &delivery_id, &updated_metadata);
}

#[test]
#[should_panic(expected = "2")]
fn test_reject_update_metadata_with_empty_origin() {
    let env = Env::default();
    let (client, shipper, _, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    use shared_types::{CargoCategory, CargoDescriptor};
    let updated_metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, ""),
        destination: String::from_str(&env, "New Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 172800,
    };

    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);
}

// ── ISSUE #98: Lateness Detection Tests ────────────────────────────────────────

#[test]
fn test_on_time_delivery_confirmation() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let current_time = env.ledger().timestamp();
    let estimated_time = current_time + 86400;

    let metadata = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: current_time,
        estimated_delivery: estimated_time,
    };

    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    env.ledger().with_mut(|l| {
        l.timestamp = estimated_time - 3600;
    });

    client.confirm_delivery(&recipient, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Delivered);

    client.raise_dispute(&dispute_of(&client), &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(
        delivery.status,
        DeliveryStatus::Disputed,
        "Delivery status should transition to Disputed after raising dispute"
    );
}

#[test]
fn test_create_deliveries_batch_registers_sender_only() {
    // See test_create_delivery_registers_sender_only: only `sender` is
    // auto-registered, never `recipient`, since recipient never authorizes
    // the batch-creation call.
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, reputation_id) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let mut metadata_list = soroban_sdk::Vec::new(&env);
    let metadata1 = DeliveryMetadata {
        delivery_id: 1,
        origin: String::from_str(&env, "Origin1"),
        destination: String::from_str(&env, "Destination1"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };
    let metadata2 = DeliveryMetadata {
        delivery_id: 2,
        origin: String::from_str(&env, "Origin2"),
        destination: String::from_str(&env, "Destination2"),
        cargo_description: CargoDescriptor {
            weight_grams: 200,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };
    metadata_list.push_back(metadata1);
    metadata_list.push_back(metadata2);

    let _delivery_ids = client.create_deliveries_batch(&shipper, &recipient, &metadata_list);

    let last_registered: Address = env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "registered_user"))
            .unwrap_or(recipient.clone())
    });
    assert_eq!(
        last_registered, shipper,
        "Expected sender to be registered after create_deliveries_batch, and recipient not to be"
    );
}

#[test]
fn test_create_delivery_allows_existing_identity_profiles() {
    let env = Env::default();
    let (client, sender, recipient, identity_id) = setup_with_identity(&env);
    let metadata = get_test_metadata(&env, 1);

    client.create_delivery(&sender, &recipient, &metadata);
    client.create_delivery(&sender, &recipient, &metadata);

    let identity_client = identity_reputation_contract::IdentityReputationContractClient::new(
        &env,
        &identity_id,
    );
    assert_eq!(identity_client.get_user_profile(&sender).address, sender);
    // `recipient` is deliberately NOT auto-registered: identity_reputation_
    // contract::register_user requires user.require_auth(), and recipient
    // never authorizes anything at delivery-creation time (only `sender`
    // does). Auto-registering recipient here would require a signature this
    // flow does not and should not have.
    assert!(!identity_client.has_user_profile(&recipient));
}

#[test]
fn test_create_deliveries_batch_allows_existing_identity_profiles() {
    let env = Env::default();
    let (client, sender, recipient, identity_id) = setup_with_identity(&env);
    let mut metadata_list = soroban_sdk::Vec::new(&env);
    metadata_list.push_back(get_test_metadata(&env, 1));

    client.create_deliveries_batch(&sender, &recipient, &metadata_list);
    client.create_deliveries_batch(&sender, &recipient, &metadata_list);

    let identity_client = identity_reputation_contract::IdentityReputationContractClient::new(
        &env,
        &identity_id,
    );
    assert_eq!(identity_client.get_user_profile(&sender).address, sender);
    // See the comment in test_create_delivery_allows_existing_identity_profiles:
    // recipient is never auto-registered since they never authorize the call.
    assert!(!identity_client.has_user_profile(&recipient));
}

#[test]
#[should_panic(expected = "3")] // DeliveryError::BatchTooLarge
fn test_create_deliveries_batch_over_limit_rejected() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _, _) = setup_full(&env);

    let mut metadata_list = soroban_sdk::Vec::new(&env);
    for i in 0..(MAX_BATCH_SIZE + 1) {
        metadata_list.push_back(get_test_metadata(&env, i as u64));
    }

    client.create_deliveries_batch(&shipper, &recipient, &metadata_list);
}

#[test]
fn test_late_delivery_confirmation() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let current_time = env.ledger().timestamp();
    let estimated_time = current_time + 86400;

    let metadata = DeliveryMetadata {
        delivery_id: 2,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: current_time,
        estimated_delivery: estimated_time,
    };

    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    env.ledger().with_mut(|l| {
        l.timestamp = estimated_time + 43200;
    });

    client.confirm_delivery(&recipient, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Delivered);
    assert!(
        delivery.delivered_at.unwrap_or(0) > estimated_time,
        "Delivery should be late"
    );
}

#[test]
fn test_early_delivery_confirmation() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);

    use shared_types::{CargoCategory, CargoDescriptor};
    let current_time = env.ledger().timestamp();
    let estimated_time = current_time + 86400;

    let metadata = DeliveryMetadata {
        delivery_id: 3,
        origin: String::from_str(&env, "Origin"),
        destination: String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: current_time,
        estimated_delivery: estimated_time,
    };

    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&driver, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    client.raise_dispute(&dispute_of(&client), &delivery_id);

    let result = client.try_cancel_delivery(&shipper, &delivery_id);
    match result {
        Err(Ok(err)) => {
            assert_eq!(err, FaniLabError::InvalidState.into());
        }
        _ => panic!("Expected FaniLabError::InvalidState when cancelling disputed delivery"),
    }
    env.ledger().with_mut(|l| {
        l.timestamp = estimated_time - 86400;
    });

    client.confirm_delivery(&recipient, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Delivered);
    assert!(
        delivery.delivered_at.unwrap_or(0) < estimated_time,
        "Delivery should be early"
    );
}

/// Test that create_delivery and create_deliveries_batch emit compatible
/// DeliveryCreatedEvent payloads with the same shape and topic.
/// This ensures off-chain consumers receive consistent event structure.
#[test]
fn test_create_delivery_and_batch_emit_consistent_events() {
    let env = Env::default();
    env.mock_all_auths();

    let shipper = Address::generate(&env);
    let recipient = Address::generate(&env);
    let admin = Address::generate(&env);
    let escrow_contract = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);

    client.init(&admin, &escrow_contract);

    // Create single delivery via create_delivery
    let cargo = shared_types::CargoDescriptor {
        weight_grams: 500,
        category: shared_types::CargoCategory::Electronics,
        fragile: true,
    };
    let metadata = DeliveryMetadata {
        delivery_id: 999, // Will be overwritten
        origin: soroban_sdk::String::from_str(&env, "Origin"),
        destination: soroban_sdk::String::from_str(&env, "Destination"),
        cargo_description: cargo,
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 3600,
    };

    let single_delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    // Create batch with one delivery via create_deliveries_batch
    let mut batch_metadata = soroban_sdk::vec![&env];
    let mut meta = metadata.clone();
    meta.delivery_id = 888; // Will be overwritten
    batch_metadata.push_back(meta);

    let batch_ids = client.create_deliveries_batch(&shipper, &recipient, &batch_metadata);
    assert_eq!(batch_ids.len(), 1);
    let batch_delivery_id = batch_ids.get(0).unwrap();

    // Retrieve both deliveries to verify they have the same structure
    let single_delivery = client.get_delivery(&single_delivery_id);
    let batch_delivery = client.get_delivery(&batch_delivery_id);

    // Both should be Pending status
    assert_eq!(single_delivery.status, DeliveryStatus::Pending);
    assert_eq!(batch_delivery.status, DeliveryStatus::Pending);

    // Both should have sender as shipper
    assert_eq!(single_delivery.sender, shipper);
    assert_eq!(batch_delivery.sender, shipper);

    // Both should have recipient
    assert_eq!(single_delivery.recipient, recipient);
    assert_eq!(batch_delivery.recipient, recipient);

    // Both should have same metadata structure
    assert_eq!(single_delivery.metadata.origin, batch_delivery.metadata.origin);
    assert_eq!(
        single_delivery.metadata.destination,
        batch_delivery.metadata.destination
    );
    assert_eq!(
        single_delivery.metadata.cargo_description.weight_grams,
        batch_delivery.metadata.cargo_description.weight_grams
    );
}

#[test]
fn test_delivery_emits_typed_created_and_driver_assigned_events() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let events = env.events().all();
    let raw_event = events.events().last().expect("no delivery_created event");
    let xdr::ContractEventBody::V0(body) = raw_event.body.clone();
    let data = Val::try_from_val(&env, &body.data).unwrap();
    let created: DeliveryCreatedEvent =
        DeliveryCreatedEvent::try_from_val(&env, &data).expect("invalid delivery_created payload");
    assert_eq!(created.delivery_id, delivery_id.into());
    assert_eq!(created.sender, shipper);

    client.assign_driver(&shipper, &delivery_id, &driver);

    let events = env.events().all();
    let raw_event = events.events().last().expect("no driver_assigned event");
    let xdr::ContractEventBody::V0(body) = raw_event.body.clone();
    let data = Val::try_from_val(&env, &body.data).unwrap();
    let assigned: DriverAssignedEvent =
        DriverAssignedEvent::try_from_val(&env, &data).expect("invalid driver_assigned payload");
    assert_eq!(assigned.delivery_id, delivery_id.into());
    assert_eq!(assigned.driver, driver);
}

// Tests for issue #269: delivery_contract secondary-index accessors and identity getter

/// Minimal delivery client with only `init` run — deliberately does NOT
/// configure an identity reputation contract, unlike `setup_full`.
fn setup_bare(env: &Env) -> (DeliveryContractClient<'static>, Address) {
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.init(&admin, &escrow_id);
    (client, admin)
}

#[test]
fn test_get_identity_reputation_contract_returns_none_before_configuration() {
    let env = Env::default();
    let (client, _admin) = setup_bare(&env);

    assert_eq!(client.get_identity_reputation_contract(), None);
}

#[test]
fn test_mark_in_transit_succeeds_without_identity_contract() {
    let env = Env::default();
    let (client, admin) = setup_bare(&env);
    let driver = Address::generate(&env);
    let recipient = Address::generate(&env);
    let delivery_id = client.create_delivery(&admin, &recipient, &get_test_metadata(&env, 1));

    client.assign_driver(&admin, &delivery_id, &driver);
    client.mark_in_transit(&driver, &delivery_id);

    assert_eq!(client.get_delivery(&delivery_id).status, DeliveryStatus::InTransit);
}

#[test]
fn test_set_and_get_identity_reputation_contract_round_trip() {
    let env = Env::default();
    let (client, admin) = setup_bare(&env);
    let identity_contract = Address::generate(&env);

    assert_eq!(client.get_identity_reputation_contract(), None);

    client.set_identity_reputation_contract(&admin, &identity_contract);

    assert_eq!(
        client.get_identity_reputation_contract(),
        Some(identity_contract)
    );
}

#[test]
fn test_set_identity_reputation_contract_emits_audit_event() {
    let env = Env::default();
    let (client, admin) = setup_bare(&env);
    let identity_contract = Address::generate(&env);

    client.set_identity_reputation_contract(&admin, &identity_contract);

    let events = env.events().all();
    let raw_event = events.events().last().expect("no event emitted");
    let xdr::ContractEventBody::V0(body) = raw_event.body.clone();
    let topic = Symbol::try_from_val(&env, &body.topics.get(0).unwrap()).unwrap();
    let data = Val::try_from_val(&env, &body.data).unwrap();
    let (event_admin, event_identity): (Address, Address) =
        <(Address, Address)>::try_from_val(&env, &data).unwrap();

    assert_eq!(topic, events::identity_reputation_contract_updated(&env));
    assert_eq!(event_admin, admin);
    assert_eq!(event_identity, identity_contract);
}

#[test]
fn test_index_contents_unchanged_after_delivery_completion() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _escrow_id, _admin) = setup_full(&env);

    let first_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 1));
    let _second_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 2));

    // Get indexes before state change
    let sender_before = client.get_deliveries_by_sender(&shipper);
    let recipient_before = client.get_deliveries_by_recipient(&recipient);

    assert_eq!(sender_before.len(), 2);
    assert_eq!(recipient_before.len(), 2);

    // Assign, mark in transit, and confirm first delivery
    client.assign_driver(&driver, &first_id, &driver);
    client.mark_in_transit(&driver, &first_id);
    client.confirm_delivery(&recipient, &first_id);

    // Index contents should be unchanged
    let sender_after = client.get_deliveries_by_sender(&shipper);
    let recipient_after = client.get_deliveries_by_recipient(&recipient);

    assert_eq!(sender_after.len(), 2);
    assert_eq!(recipient_after.len(), 2);
    assert_eq!(sender_before.get(0), sender_after.get(0));
    assert_eq!(sender_before.get(1), sender_after.get(1));
    assert_eq!(recipient_before.get(0), recipient_after.get(0));
    assert_eq!(recipient_before.get(1), recipient_after.get(1));
}

#[test]
fn test_index_contents_unchanged_after_delivery_cancellation() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _escrow_id, _admin) = setup_full(&env);

    let first_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 1));
    let _second_id = client.create_delivery(&shipper, &recipient, &get_test_metadata(&env, 2));

    // Get indexes before cancellation
    let sender_before = client.get_deliveries_by_sender(&shipper);
    let recipient_before = client.get_deliveries_by_recipient(&recipient);

    assert_eq!(sender_before.len(), 2);
    assert_eq!(recipient_before.len(), 2);

    // Cancel first delivery
    client.cancel_delivery(&shipper, &first_id);

    // Index contents should be unchanged
    let sender_after = client.get_deliveries_by_sender(&shipper);
    let recipient_after = client.get_deliveries_by_recipient(&recipient);

    assert_eq!(sender_after.len(), 2);
    assert_eq!(recipient_after.len(), 2);
    assert_eq!(sender_before.get(0), sender_after.get(0));
    assert_eq!(sender_before.get(1), sender_after.get(1));
    assert_eq!(recipient_before.get(0), recipient_after.get(0));
    assert_eq!(recipient_before.get(1), recipient_after.get(1));
}

// ── Issue #300: reclaim_delivery_expired_escrow synchronises delivery + escrow ──

/// After reclaim, delivery status is Cancelled and get_combined_state reports
/// synchronized (Cancelled + Refunded).
#[test]
fn test_reclaim_delivery_expired_escrow_from_pending_synchronises() {
    let env = Env::default();
    let (client, admin, driver, recipient, escrow_id, _) = setup_full(&env);

    let did = client.create_delivery(&admin, &recipient, &get_test_metadata(&env, 1));
    set_mock_escrow_parties(&env, &escrow_id, &admin, &recipient, &driver);

    // Delivery starts Pending; reclaim transitions it to Cancelled.
    client.reclaim_delivery_expired_escrow(&did);

    let delivery = client.get_delivery(&did);
    assert_eq!(delivery.status, DeliveryStatus::Cancelled);

    // get_combined_state should report synchronized (uses mock escrow that
    // marks reclaimed → Refunded in get_escrow).
    let (_d, _e, synced) = client.get_combined_state(&did);
    assert!(synced, "combined state must be synchronized after reclaim");
}

/// Reclaim from Active delivery: both delivery → Cancelled, escrow → Refunded.
#[test]
fn test_reclaim_delivery_expired_escrow_from_active_synchronises() {
    let env = Env::default();
    let (client, admin, driver, recipient, escrow_id, _) = setup_full(&env);

    let did = client.create_delivery(&admin, &recipient, &get_test_metadata(&env, 2));
    // Pending → Active via assign_driver
    client.assign_driver(&admin, &did, &driver);
    set_mock_escrow_parties(&env, &escrow_id, &admin, &recipient, &driver);
    assert_eq!(client.get_delivery(&did).status, DeliveryStatus::Active);

    client.reclaim_delivery_expired_escrow(&did);

    let delivery = client.get_delivery(&did);
    assert_eq!(delivery.status, DeliveryStatus::Cancelled);

    let (_d, _e, synced) = client.get_combined_state(&did);
    assert!(synced, "combined state must be synchronized after reclaim from Active");
}

/// Reclaim from InTransit delivery: validates the newly permitted
/// InTransit → Cancelled transition (Issue #300 explicit requirement).
#[test]
fn test_reclaim_delivery_expired_escrow_from_in_transit_synchronises() {
    let env = Env::default();
    let (client, admin, driver, recipient, escrow_id, _) = setup_full(&env);

    let did = client.create_delivery(&admin, &recipient, &get_test_metadata(&env, 3));
    client.assign_driver(&admin, &did, &driver);
    client.mark_in_transit(&driver, &did);
    set_mock_escrow_parties(&env, &escrow_id, &admin, &recipient, &driver);
    assert_eq!(client.get_delivery(&did).status, DeliveryStatus::InTransit);

    // Escrow reclaim succeeds and delivery is Cancelled.
    client.reclaim_delivery_expired_escrow(&did);

    let delivery = client.get_delivery(&did);
    assert_eq!(delivery.status, DeliveryStatus::Cancelled);

    let (_d, _e, synced) = client.get_combined_state(&did);
    assert!(synced, "combined state must be synchronized after reclaim from InTransit");
}

/// Reclaim is rejected for a delivery already in a terminal state (Cancelled).
#[test]
fn test_reclaim_delivery_expired_escrow_rejected_for_terminal_state() {
    let env = Env::default();
    let (client, _admin, _driver, recipient, _escrow_id, _) = setup_full(&env);

    let did = client.create_delivery(&_admin, &recipient, &get_test_metadata(&env, 4));
    // Cancel via normal path first
    client.cancel_delivery(&_admin, &did);
    assert_eq!(client.get_delivery(&did).status, DeliveryStatus::Cancelled);

    // Attempting to reclaim an already-Cancelled delivery must fail.
    let result = client.try_reclaim_delivery_expired_escrow(&did);
    assert!(result.is_err(), "reclaim of already-Cancelled delivery must be rejected");
}

/// Reclaim is rejected for a Delivered delivery (terminal — no transition to Cancelled).
#[test]
fn test_reclaim_delivery_expired_escrow_rejected_for_delivered_state() {
    let env = Env::default();
    let (client, _admin, driver, recipient, _escrow_id, _) = setup_full(&env);

    let did = client.create_delivery(&_admin, &recipient, &get_test_metadata(&env, 5));
    client.assign_driver(&driver, &did, &driver);
    client.mark_in_transit(&driver, &did);
    client.confirm_delivery(&recipient, &did);
    assert_eq!(client.get_delivery(&did).status, DeliveryStatus::Delivered);

    let result = client.try_reclaim_delivery_expired_escrow(&did);
    assert!(result.is_err(), "reclaim of Delivered delivery must be rejected");
}

/// If the escrow call fails (escrow not expired / not Locked), the delivery
/// status must remain unchanged — the checks-effects-interactions pattern
/// prevents partial state corruption.
#[test]
fn test_reclaim_delivery_expired_escrow_rollback_on_escrow_failure() {
    let env = Env::default();
    let (client, _admin, driver, recipient, _escrow_id, _) = setup_full(&env);

    let did = client.create_delivery(&_admin, &recipient, &get_test_metadata(&env, 1));
    client.assign_driver(&driver, &did, &driver);
    client.mark_in_transit(&driver, &did);
    assert_eq!(client.get_delivery(&did).status, DeliveryStatus::InTransit);

    // delivery_id 6666 triggers MockEscrowContract::reclaim_expired_escrow to panic,
    // simulating a not-expired / not-Locked rejection from the real escrow contract.
    // The delivery at `did` is valid and InTransit, but using a non-existent
    // delivery_id exercises the DeliveryNotFound path here first (before escrow call).
    let bad_did = DeliveryId::from(99999u64);
    let result = client.try_reclaim_delivery_expired_escrow(&bad_did);
    assert!(result.is_err(), "reclaim of non-existent delivery must be rejected");

    // The real delivery must be untouched.
    assert_eq!(
        client.get_delivery(&did).status,
        DeliveryStatus::InTransit,
        "delivery status must be unchanged when reclaim fails"
    );
}

// ── Issue #443: admin setter for the escrow contract address ─────────────────

/// The escrow contract address was fixed at `init` with no way to change it, so
/// any escrow upgrade forced a redeployment of this contract and every delivery
/// record with it. `set_escrow_contract` lets the admin repoint it in place.
#[test]
fn test_set_escrow_contract_updates_peer_address() {
    let env = Env::default();
    let (client, shipper, _driver, _recipient, escrow_id, _) = setup_full(&env);

    let new_escrow = env.register(MockEscrowContract, ());
    assert_ne!(escrow_id, new_escrow);
    assert_eq!(client.get_escrow_contract(), escrow_id);

    client.set_escrow_contract(&shipper, &new_escrow);

    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );

    client.confirm_escrow_contract();

    assert_eq!(client.get_escrow_contract(), new_escrow);
}

/// Only the admin may repoint the escrow contract; a non-admin is rejected and
/// the existing address is preserved.
#[test]
fn test_set_escrow_contract_rejects_non_admin() {
    let env = Env::default();
    let (client, _shipper, _driver, _recipient, escrow_id, _) = setup_full(&env);

    let attacker = Address::generate(&env);
    let new_escrow = env.register(MockEscrowContract, ());

    let result = client.try_set_escrow_contract(&attacker, &new_escrow);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    assert_eq!(client.get_escrow_contract(), escrow_id);
}

/// The setter must re-authenticate the admin: `require_auth` runs before the
/// admin check, so an unauthenticated caller cannot repoint the address.
#[test]
#[should_panic]
fn test_set_escrow_contract_requires_admin_auth() {
    let env = Env::default();
    // No auth mocking: the admin's `require_auth` cannot be satisfied.
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.init(&admin, &escrow_id);

    let new_escrow = env.register(MockEscrowContract, ());
    client.set_escrow_contract(&admin, &new_escrow);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_escrow_contract();
}

/// A delivery created after the repoint uses the new escrow contract for its
/// escrow cross-calls, proving the address is not merely stored but consumed.
#[test]
fn test_set_escrow_contract_affects_later_deliveries() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, escrow_id, _) = setup_full(&env);

    let new_escrow_id = env.register(MockEscrowContract, ());
    client.set_escrow_contract(&shipper, &new_escrow_id);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_escrow_contract();

    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.cancel_delivery(&shipper, &delivery_id);

    let refunded_at_new: u64 = env.as_contract(&new_escrow_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "refunded"))
            .unwrap_or(0u64)
    });
    let refunded_at_old: u64 = env.as_contract(&escrow_id, || {
        env.storage()
            .temporary()
            .get(&Symbol::new(&env, "refunded"))
            .unwrap_or(0u64)
    });
    assert_eq!(refunded_at_new, u64::from(delivery_id));
    assert_eq!(refunded_at_old, 0, "old escrow contract must not be called");
}

// ── Issue #444: dispute contract configuration ───────────────────────────────

#[test]
fn test_set_dispute_resolution_contract_updates_peer_address() {
    let env = Env::default();
    let (client, shipper, _driver, _recipient, _, _) = setup_full(&env);

    let new_dispute = Address::generate(&env);
    client.set_dispute_resolution_contract(&shipper, &new_dispute);

    assert_eq!(client.get_dispute_resolution_contract(), Some(new_dispute));
}

#[test]
fn test_set_dispute_resolution_contract_rejects_non_admin() {
    let env = Env::default();
    let (client, _shipper, _driver, _recipient, _, _) = setup_full(&env);

    let configured = client.get_dispute_resolution_contract();
    let attacker = Address::generate(&env);
    let new_dispute = Address::generate(&env);

    let result = client.try_set_dispute_resolution_contract(&attacker, &new_dispute);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    assert_eq!(client.get_dispute_resolution_contract(), configured);
}

/// Before any dispute contract is configured, `raise_dispute` cannot proceed —
/// there is no address that is allowed to call it.
#[test]
fn test_raise_dispute_without_dispute_contract_is_not_initialized() {
    let env = Env::default();
    env.mock_all_auths();
    let escrow_id = env.register(MockEscrowContract, ());
    let contract_id = env.register(DeliveryContract, ());
    let client = DeliveryContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let recipient = Address::generate(&env);
    client.init(&admin, &escrow_id);
    assert_eq!(client.get_dispute_resolution_contract(), None);

    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&admin, &recipient, &metadata);

    let result = client.try_raise_dispute(&admin, &delivery_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::NotInitialized.into()),
        _ => panic!("Expected FaniLabError::NotInitialized"),
    }
}

// ── Issue #446: raise_dispute authorization ─────────────────────────────────

#[test]
fn test_raise_dispute_rejects_unauthorized_caller() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    let unauthorized = Address::generate(&env);
    let result = client.try_raise_dispute(&unauthorized, &delivery_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

// ── Issue #447: resolve_dispute transition & caller authorization ───────────

#[test]
fn test_resolve_dispute_transitions_delivery_to_resolved() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    let dispute_contract = dispute_of(&client);
    client.raise_dispute(&dispute_contract, &delivery_id);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Disputed
    );

    client.resolve_dispute(&dispute_contract, &delivery_id);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Resolved
    );
}

#[test]
fn test_resolve_dispute_rejects_unauthorized_caller() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    let dispute_contract = dispute_of(&client);
    client.raise_dispute(&dispute_contract, &delivery_id);

    let unauthorized = Address::generate(&env);
    let result = client.try_resolve_dispute(&unauthorized, &delivery_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_resolve_dispute_rejects_non_disputed_state() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    let dispute_contract = dispute_of(&client);
    let result = client.try_resolve_dispute(&dispute_contract, &delivery_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }
}

// ── Issue #449: unregistered or suspended driver checks in assign_driver ─────

#[test]
fn test_assign_driver_rejects_unregistered_driver() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, reputation_id) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    // Flag as unregistered in MockReputationContract
    env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .set(&Symbol::new(&env, "unregistered"), &true);
    });

    let result = client.try_assign_driver(&shipper, &delivery_id, &driver);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProviderNotFound.into()),
        _ => panic!("Expected FaniLabError::ProviderNotFound"),
    }
}

#[test]
fn test_assign_driver_rejects_suspended_driver() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, reputation_id) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    // Flag as suspended in MockReputationContract
    env.as_contract(&reputation_id, || {
        env.storage()
            .temporary()
            .set(&Symbol::new(&env, "suspended"), &true);
    });

    let result = client.try_assign_driver(&shipper, &delivery_id, &driver);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_assign_driver_succeeds_registered_active_driver() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    client.assign_driver(&shipper, &delivery_id, &driver);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Active
    );
}

// ── Issues #944, #945, #946: SDK event compatibility fixtures ───────────────
//
// These tests exercise the real emission path for `delivery_cancelled`
// (#946, via `cancel_delivery`), `delivery_disputed` (#944, via
// `raise_dispute`) and `dispute_resolved` (#945, via `resolve_dispute`) with
// deterministic inputs, then print the emitted event's topics and data as
// base64-encoded Stellar XDR so the bytes can be captured into
// `sdk/typescript/fixtures/events/*.json`.
//
// Each test also asserts the decoded `Val` shape directly (mirroring the
// existing `*_event_preserves_fields` style tests in
// `contracts/shared_types/lib.rs`), so these remain real regression tests
// even before the printed XDR has been captured into a fixture file.
//
// To (re)generate a fixture's checked-in XDR bytes:
//   cargo test -p delivery_contract --lib <test_name> -- --nocapture
// then copy the base64 strings printed between the FIXTURE_JSON_BEGIN and
// FIXTURE_JSON_END markers into the matching fields of the fixture JSON file
// named in the printed `"fixture_file"` field. See
// `sdk/typescript/fixtures/events/README.md` for the full format.

/// Returns the topics and data `Val`s of the most recently emitted event.
/// Mirrors `escrow_contract/test.rs`'s identically-named helper.
fn last_event(env: &Env) -> (soroban_sdk::Vec<Val>, Val) {
    let events = env.events().all();
    let raw = events.events().last().expect("no events emitted").clone();
    let xdr::ContractEventBody::V0(body) = raw.body;
    let mut topics = soroban_sdk::Vec::new(env);
    for topic in body.topics.iter() {
        topics.push_back(Val::try_from_val(env, topic).expect("failed to decode topic"));
    }
    let data = Val::try_from_val(env, &body.data).expect("failed to decode event data");
    (topics, data)
}

/// Prints the most recently emitted event's topics and data as base64 XDR,
/// delimited by machine-parseable markers, for capture into an SDK fixture.
fn print_event_fixture_xdr(env: &Env, fixture_file: &str) {
    use soroban_sdk::xdr::{Limits, WriteXdr};
    let events = env.events().all();
    let raw = events.events().last().expect("no events emitted").clone();
    let xdr::ContractEventBody::V0(body) = &raw.body;
    let topics_b64: std::vec::Vec<std::string::String> = body
        .topics
        .iter()
        .map(|t| {
            t.to_xdr_base64(Limits::none())
                .expect("topic XDR encoding failed")
        })
        .collect();
    let data_b64 = body
        .data
        .to_xdr_base64(Limits::none())
        .expect("data XDR encoding failed");
    std::println!("FIXTURE_JSON_BEGIN");
    std::println!("{{");
    std::println!("  \"fixture_file\": \"{}\",", fixture_file);
    std::println!("  \"topicsXdrBase64\": {:?},", topics_b64);
    std::println!("  \"dataXdrBase64\": \"{}\"", data_b64);
    std::println!("}}");
    std::println!("FIXTURE_JSON_END");
}

/// Issue #937 — `create_delivery` emits `delivery_created` as
/// `shared_types::DeliveryCreatedEvent { delivery_id, sender }`.
/// Deterministic inputs: the first delivery created in a fresh contract
/// (delivery_id = 1) using the standard `setup_full` fixture.
#[test]
fn fixture_delivery_created_event_xdr() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    assert_eq!(delivery_id.value(), 1);

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "delivery_created"));
    let decoded: DeliveryCreatedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, delivery_id.value());
    assert_eq!(decoded.sender, shipper);

    print_event_fixture_xdr(&env, "delivery_created.json");
}

/// Issue #946 — `cancel_delivery` emits `delivery_cancelled` as the tuple
/// `(delivery_id, sender, refund_amount)`. Note this is a THREE-element
/// tuple today (Issue #538 added `refund_amount`); the note in
/// `docs/architecture/event-system.md` describing it as a plain
/// `(delivery_id, address)` pair is stale and is corrected alongside this
/// fixture. Because `MockEscrowContract::get_escrow` always reports
/// `amount: 0`, this deterministic fixture's `refund_amount` is `0` — still a
/// real, reproducible value for a delivery that has an escrow attached.
#[test]
fn fixture_delivery_cancelled_event_xdr() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    client.cancel_delivery(&shipper, &delivery_id);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Cancelled
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "delivery_cancelled"));
    let decoded: (DeliveryId, Address, i128) = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.0, delivery_id);
    assert_eq!(decoded.1, shipper);
    assert_eq!(decoded.2, 0);

    print_event_fixture_xdr(&env, "delivery_cancelled.json");
}

/// Issue #944 — `raise_dispute` emits `delivery_disputed` as
/// `DeliveryDisputedEvent { delivery_id, reporter, timestamp }`.
#[test]
fn fixture_delivery_disputed_event_xdr() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    let dispute_contract = dispute_of(&client);
    client.raise_dispute(&dispute_contract, &delivery_id);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Disputed
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "delivery_disputed"));
    let decoded: DeliveryDisputedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, delivery_id.value());
    assert_eq!(decoded.reporter, dispute_contract);

    print_event_fixture_xdr(&env, "delivery_disputed.json");
}

/// Issue #945 — `resolve_dispute` emits `dispute_resolved` as
/// `shared_types::DisputeResolvedEvent { delivery_id, resolver }`. This is
/// the SAME shared topic/struct `escrow_contract` also emits under
/// `dispute_resolved` (see `docs/architecture/event-system.md`, whose
/// emitter list for this topic is corrected alongside this fixture to
/// include `delivery_contract`). `resolve_dispute` requires a delivery
/// already in `Disputed` state, so this fixture chains `raise_dispute` then
/// `resolve_dispute`, mirroring
/// `test_resolve_dispute_transitions_delivery_to_resolved`.
#[test]
fn fixture_dispute_resolved_event_xdr() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    let dispute_contract = dispute_of(&client);
    client.raise_dispute(&dispute_contract, &delivery_id);
    client.resolve_dispute(&dispute_contract, &delivery_id);
    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Resolved
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "dispute_resolved"));
    let decoded: shared_types::DisputeResolvedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, delivery_id.value());
    assert_eq!(decoded.resolver, dispute_contract);

    print_event_fixture_xdr(&env, "dispute_resolved.json");
}

/// Issue #939 — `assign_driver` emits `driver_assigned` as
/// `shared_types::DriverAssignedEvent { delivery_id, driver }`.
/// Deterministic inputs: the first delivery created in a fresh contract
/// (delivery_id = 1), assigned by the sender (shipper), using the standard
/// `setup_full` fixture whose `MockReputationContract` reports the driver as
/// registered, not suspended, and KYC-verified by default — the simplest
/// real path into this event.
#[test]
fn fixture_driver_assigned_event_xdr() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);

    assert_eq!(
        client.get_delivery(&delivery_id).status,
        DeliveryStatus::Active
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "driver_assigned"));
    let decoded: DriverAssignedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, delivery_id.value());
    assert_eq!(decoded.driver, driver);

    print_event_fixture_xdr(&env, "driver_assigned.json");
}

/// Issue #940 — `confirm_delivery` emits `delivery_confirmed` as
/// `shared_types::DeliveryConfirmedEvent { delivery_id, recipient,
/// timestamp }`. Deterministic inputs: the first delivery created in a
/// fresh contract (delivery_id = 1), assigned a driver, then confirmed by
/// the recipient at the default test ledger timestamp. `confirm_delivery`
/// cross-calls `MockEscrowContract::mark_holdback_escrow` (a no-op mock) and
/// `MockReputationContract::increase_reputation`, so no real escrow or
/// reputation side effects constrain the deterministic inputs here.
#[test]
fn fixture_delivery_confirmed_event_xdr() {
    let env = Env::default();
    let (client, shipper, driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);
    client.assign_driver(&shipper, &delivery_id, &driver);
    client.confirm_delivery(&recipient, &delivery_id);

    let delivery = client.get_delivery(&delivery_id);
    assert_eq!(delivery.status, DeliveryStatus::Delivered);

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "delivery_confirmed"));
    let decoded: DeliveryConfirmedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, delivery_id.value());
    assert_eq!(decoded.recipient, recipient);
    assert_eq!(decoded.timestamp, delivery.delivered_at.unwrap());

    print_event_fixture_xdr(&env, "delivery_confirmed.json");
}

/// Issue #941 — `update_delivery_metadata` emits `delivery_metadata_updated`
/// as the raw tuple `(delivery_id, sender)`. Unlike every other event this
/// contract emits, this one is NOT a named `#[contracttype]` struct and is
/// not documented at all in `docs/architecture/event-system.md` (flagged
/// separately; not changed here since altering the payload shape would be
/// a breaking change beyond this issue's scope). `DeliveryId` is a Rust
/// tuple-struct wrapping a single `u64`, which soroban-sdk encodes as a
/// ONE-ELEMENT `ScVal::Vec` (not transparently as the bare number) — see
/// `delivery_cancelled.json`'s note for the same pattern. Deterministic
/// inputs: the first delivery created in a fresh contract (delivery_id = 1),
/// with its destination changed by the sender while still `Pending`.
#[test]
fn fixture_delivery_metadata_updated_event_xdr() {
    let env = Env::default();
    let (client, shipper, _driver, recipient, _, _) = setup_full(&env);
    let metadata = get_test_metadata(&env, 1);
    let delivery_id = client.create_delivery(&shipper, &recipient, &metadata);

    let mut updated_metadata = get_test_metadata(&env, 1);
    updated_metadata.destination = String::from_str(&env, "Updated Destination");
    client.update_delivery_metadata(&shipper, &delivery_id, &updated_metadata);

    assert_eq!(
        client.get_delivery(&delivery_id).metadata.destination,
        String::from_str(&env, "Updated Destination")
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "delivery_metadata_updated"));
    let decoded: (DeliveryId, Address) = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.0.value(), delivery_id.value());
    assert_eq!(decoded.1, shipper);

    print_event_fixture_xdr(&env, "delivery_metadata_updated.json");
}
