extern crate std;

use super::*;
use delivery_contract::DeliveryContract;
use escrow_contract::EscrowContract;
use identity_reputation_contract::IdentityReputationContract;
use shared_types::{CargoCategory, CargoDescriptor, DeliveryMetadata, DeliveryStatus, EscrowStatus};
use soroban_sdk::{
    testutils::{storage::Persistent as _, Address as _, Events, Ledger as _},
    xdr, Address, Env, Symbol, TryFromVal, TryIntoVal, Val,
};

/// Decode the most recently published event into the (contract, topics, data)
/// shape the SDK <27 `env.events().all()` used to return directly, since
/// SDK 27's `ContractEvents` only exposes the raw XDR form.
fn last_event(env: &Env) -> (Address, soroban_sdk::Vec<Val>, Val) {
    let events = env.events().all();
    let raw = events.events().last().expect("no events emitted").clone();
    let contract_id = raw.contract_id.expect("event missing contract id");
    let address: Address = xdr::ScVal::Address(xdr::ScAddress::Contract(contract_id))
        .try_into_val(env)
        .expect("failed to decode contract address");
    let xdr::ContractEventBody::V0(body) = raw.body;
    let mut topics = soroban_sdk::Vec::new(env);
    for topic in body.topics.iter() {
        topics.push_back(Val::try_from_val(env, topic).expect("failed to decode topic"));
    }
    let data = Val::try_from_val(env, &body.data).expect("failed to decode event data");
    (address, topics, data)
}

/// Convenience for call sites that don't need to exercise multi-sig: an
/// empty co-signers vec, satisfying a threshold-1 fleet by `caller`/`owner`
/// alone. See `test_signer_threshold_is_enforced_for_fleet_actions` and
/// `test_signer_threshold_satisfied_by_co_signers` for actual threshold-2+
/// coverage.
fn no_co_signers(env: &Env) -> soroban_sdk::Vec<Address> {
    soroban_sdk::Vec::new(env)
}

fn advance_peer_contract_change_timelock(env: &Env) {
    env.ledger().set_timestamp(
        env.ledger().timestamp() + PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
}

fn setup_test() -> (Env, FleetManagementContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(FleetManagementContract, ());
    let client = FleetManagementContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.init(&admin);

    (env, client, admin)
}

/// Helper: register a fleet and return (fleet_id, owner, treasury).
fn register_fleet(env: &Env, client: &FleetManagementContractClient) -> (u64, Address, Address) {
    let owner = Address::generate(env);
    let treasury = Address::generate(env);
    let fleet_id = client.register_fleet(&owner, &treasury);
    (fleet_id, owner, treasury)
}

// ── Issue #67 tests ───────────────────────────────────────────────────────────

#[test]
fn test_init_sets_admin_and_counter() {
    let (env, client, admin) = setup_test();

    let stored_admin: Address = env.as_contract(&client.address, || {
        env.storage().instance().get(&StorageKey::Admin).unwrap()
    });
    assert_eq!(stored_admin, admin);

    let counter: u64 = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get(&DataKey::FleetCounter)
            .unwrap()
    });
    assert_eq!(counter, 0);
}

#[test]
#[should_panic(expected = "Error(Contract, #2)")]
fn test_init_twice_panics() {
    let (_env, client, admin) = setup_test();
    client.init(&admin);
}

#[test]
fn test_register_fleet_creates_profile_with_expected_fields() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);

    let fleet_id = client.register_fleet(&owner, &treasury);
    assert_eq!(fleet_id, 1);

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.fleet_id, 1);
    assert_eq!(profile.owner, owner);
    assert_eq!(profile.treasury, treasury);
    assert_eq!(profile.total_active_drivers, 0);
}

#[test]
fn test_register_fleet_rejects_owner_as_treasury() {
    let (env, client, _admin) = setup_test();
    let owner = Address::generate(&env);

    let result = client.try_register_fleet(&owner, &owner);
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration"),
    }
}

#[test]
fn test_register_fleet_increments_counter() {
    let (env, client, _admin) = setup_test();

    let owner_a = Address::generate(&env);
    let treasury_a = Address::generate(&env);
    let owner_b = Address::generate(&env);
    let treasury_b = Address::generate(&env);

    let id_a = client.register_fleet(&owner_a, &treasury_a);
    let id_b = client.register_fleet(&owner_b, &treasury_b);

    assert_eq!(id_a, 1);
    assert_eq!(id_b, 2);

    let profile_b = client.get_fleet(&id_b);
    assert_eq!(profile_b.owner, owner_b);
    assert_eq!(profile_b.treasury, treasury_b);
}

#[test]
fn test_register_fleet_emits_event() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let last_event = last_event(&env);

    assert_eq!(last_event.0, client.address.clone());

    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "fleet_registered"));

    let data: FleetRegisteredEvent =
        FleetRegisteredEvent::try_from_val(&env, &last_event.2).unwrap();
    assert_eq!(data.fleet_id, fleet_id);
    assert_eq!(data.owner, owner);
    assert_eq!(data.treasury, treasury);
}

#[test]
fn test_admin_reassign_fleet_owner_resets_signers() {
    let (env, client, admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);
    let signer2 = Address::generate(&env);
    let new_owner = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2);
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &soroban_sdk::Vec::new(&env));

    client.admin_reassign_fleet_owner(&admin, &fleet_id, &new_owner);
    assert_eq!(client.get_fleet(&fleet_id).owner, owner);
    assert_eq!(
        client
            .get_pending_fleet_owner_reassignment(&fleet_id)
            .unwrap()
            .new_owner,
        new_owner
    );
    let attacker = Address::generate(&env);
    let wrong_acceptor = client.try_accept_fleet_owner_reassignment(&attacker, &fleet_id);
    match wrong_acceptor {
        Err(Ok(err)) => assert_eq!(err, FleetError::Unauthorized.into()),
        _ => panic!("Expected only the proposed owner to accept reassignment"),
    }
    assert_eq!(client.get_fleet(&fleet_id).owner, owner);
    client.accept_fleet_owner_reassignment(&new_owner, &fleet_id);

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.owner, new_owner);
    assert_eq!(profile.treasury, treasury);
    assert_eq!(profile.signers.len(), 1u32);
    assert_eq!(profile.signers.get(0).unwrap(), new_owner);
    assert_eq!(profile.signature_threshold, 1u32);
}

#[test]
fn test_admin_reassign_fleet_owner_requires_admin() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let attacker = Address::generate(&env);
    let new_owner = Address::generate(&env);

    let result = client.try_admin_reassign_fleet_owner(&attacker, &fleet_id, &new_owner);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    assert_eq!(client.get_fleet(&fleet_id).owner, owner);
    assert_eq!(client.get_pending_fleet_owner_reassignment(&fleet_id), None);
}

#[test]
fn test_admin_force_update_treasury_bypasses_timelock_and_clears_pending_change() {
    let (env, client, admin) = setup_test();
    let (fleet_id, owner, old_treasury) = register_fleet(&env, &client);
    let proposed_treasury = Address::generate(&env);
    let emergency_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &proposed_treasury, &no_co_signers(&env));
    client.admin_force_update_treasury(&admin, &fleet_id, &emergency_treasury);

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.treasury, emergency_treasury);
    assert_ne!(profile.treasury, old_treasury);
    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);
}

// Issue #441 — evicted owner's pending treasury update must be discarded.
#[test]
fn test_admin_reassign_fleet_owner_clears_pending_treasury_change() {
    let (env, client, admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);
    let malicious_treasury = Address::generate(&env);
    let new_owner = Address::generate(&env);

    // The soon-to-be-evicted owner proposes a treasury redirect.
    client.update_fleet_treasury(&owner, &fleet_id, &malicious_treasury, &no_co_signers(&env));
    assert_eq!(
        client
            .get_pending_treasury_update(&fleet_id)
            .unwrap()
            .treasury,
        malicious_treasury
    );

    client.admin_reassign_fleet_owner(&admin, &fleet_id, &new_owner);
    assert_eq!(
        client.get_pending_treasury_update(&fleet_id).unwrap().treasury,
        malicious_treasury
    );
    client.accept_fleet_owner_reassignment(&new_owner, &fleet_id);

    // The in-flight proposal is gone, so it can never be confirmed later.
    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);

    // Even once the original timelock has elapsed, confirming fails and the
    // treasury stays with the original (secure) value.
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + TREASURY_CHANGE_TIMELOCK_SECONDS);
    let result = client.try_confirm_fleet_treasury_update(&fleet_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::NoPendingTreasuryChange.into()),
        _ => panic!("Expected FleetError::NoPendingTreasuryChange"),
    }
    assert_eq!(client.get_fleet(&fleet_id).treasury, treasury);
    assert_ne!(client.get_fleet(&fleet_id).treasury, malicious_treasury);
}

#[test]
fn test_admin_reassign_fleet_owner_without_pending_treasury_change() {
    let (env, client, admin) = setup_test();
    let (fleet_id, _owner, treasury) = register_fleet(&env, &client);
    let new_owner = Address::generate(&env);

    client.admin_reassign_fleet_owner(&admin, &fleet_id, &new_owner);
    client.accept_fleet_owner_reassignment(&new_owner, &fleet_id);

    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);
    assert_eq!(client.get_fleet(&fleet_id).treasury, treasury);
}

#[test]
fn test_admin_reassign_fleet_owner_rejects_treasury_address() {
    let (env, client, admin) = setup_test();
    let (fleet_id, _owner, treasury) = register_fleet(&env, &client);

    let result = client.try_admin_reassign_fleet_owner(&admin, &fleet_id, &treasury);
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration"),
    }
}

#[test]
fn test_admin_force_update_treasury_rejects_owner_and_current_treasury() {
    let (env, client, admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);

    for invalid_treasury in [&owner, &treasury] {
        let result =
            client.try_admin_force_update_treasury(&admin, &fleet_id, invalid_treasury);
        match result {
            Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
            _ => panic!("Expected FleetError::InvalidConfiguration"),
        }
    }

    assert_eq!(client.get_fleet(&fleet_id).treasury, treasury);
}

#[test]
fn test_admin_force_update_treasury_requires_admin() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, treasury) = register_fleet(&env, &client);
    let attacker = Address::generate(&env);
    let new_treasury = Address::generate(&env);

    let result = client.try_admin_force_update_treasury(&attacker, &fleet_id, &new_treasury);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    assert_eq!(client.get_fleet(&fleet_id).treasury, treasury);
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_get_fleet_unknown_id_panics() {
    let (_env, client, _admin) = setup_test();
    client.get_fleet(&999);
}

#[test]
fn test_update_fleet_treasury_does_not_apply_immediately() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, old_treasury) = register_fleet(&env, &client);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));

    // Proposing a change must not redirect payouts until confirmed.
    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.treasury, old_treasury);

    let pending = client.get_pending_treasury_update(&fleet_id).unwrap();
    assert_eq!(pending.treasury, new_treasury);
}

#[test]
fn test_update_fleet_treasury_rejects_owner_and_current_treasury() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);

    for invalid_treasury in [&owner, &treasury] {
        let result = client.try_update_fleet_treasury(
            &owner,
            &fleet_id,
            invalid_treasury,
            &no_co_signers(&env),
        );
        match result {
            Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
            _ => panic!("Expected FleetError::InvalidConfiguration"),
        }
    }

    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);
}

#[test]
fn test_update_fleet_treasury_emits_proposed_event_immediately() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));

    let last_event = last_event(&env);

    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "fleet_treasury_change_proposed"));

    let data: FleetTreasuryChangeProposedEvent =
        FleetTreasuryChangeProposedEvent::try_from_val(&env, &last_event.2).unwrap();
    assert_eq!(data.fleet_id, fleet_id);
    assert_eq!(data.owner, owner);
    assert_eq!(data.current_treasury, treasury);
    assert_eq!(data.proposed_treasury, new_treasury);
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn test_update_fleet_treasury_rejects_non_owner() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);
    let attacker = Address::generate(&env);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&attacker, &fleet_id, &new_treasury, &no_co_signers(&env));
}

#[test]
#[should_panic(expected = "Error(Contract, #13)")]
fn test_confirm_fleet_treasury_update_before_timelock_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));
    // Timelock has not elapsed yet — must panic.
    client.confirm_fleet_treasury_update(&fleet_id);
}

#[test]
#[should_panic(expected = "Error(Contract, #8)")]
fn test_confirm_fleet_treasury_update_without_pending_change_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);

    // No treasury change was ever proposed — must panic.
    client.confirm_fleet_treasury_update(&fleet_id);
}

#[test]
fn test_confirm_fleet_treasury_update_applies_after_timelock() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _old_treasury) = register_fleet(&env, &client);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + TREASURY_CHANGE_TIMELOCK_SECONDS);
    client.confirm_fleet_treasury_update(&fleet_id);

    // Capture the event right after the mutating call — subsequent read-only
    // calls don't emit anything and the test harness only surfaces events
    // from the most recent invocation.
    let last_event = last_event(&env);
    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "fleet_treasury_updated"));

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.treasury, new_treasury);
    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);
}

/// Issue #467: a treasury change proposed while the fleet was active must not
/// be confirmable after the fleet has been deactivated. `update_fleet_treasury`
/// already refuses to propose on an inactive fleet; the confirmation step is
/// permissionless, so without an `active` check the pending change could still
/// be applied during the timelock window and mutate the frozen `FleetProfile`.
#[test]
fn test_confirm_fleet_treasury_update_rejected_after_deactivation() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _old_treasury) = register_fleet(&env, &client);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));

    // The fleet is shut down while the timelock is still running.
    client.deactivate_fleet(&owner, &fleet_id);
    assert!(!client.get_fleet(&fleet_id).active);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + TREASURY_CHANGE_TIMELOCK_SECONDS);

    // Confirmation must be rejected: the deactivated fleet's core
    // configuration is frozen for historical auditing.
    let result = client.try_confirm_fleet_treasury_update(&fleet_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::FleetInactive.into()),
        _ => panic!("Expected FleetError::FleetInactive"),
    }
}

/// Non-regression companion to the test above: the rejection must leave the
/// profile untouched (no partial mutation) and the pending entry in place, so a
/// reactivated fleet can still finalize the change.
#[test]
fn test_pending_treasury_survives_rejected_confirmation_after_deactivation() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, old_treasury) = register_fleet(&env, &client);
    let new_treasury = Address::generate(&env);

    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));
    client.deactivate_fleet(&owner, &fleet_id);
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + TREASURY_CHANGE_TIMELOCK_SECONDS);

    let _ = client.try_confirm_fleet_treasury_update(&fleet_id);

    // Treasury unchanged while deactivated.
    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.treasury, old_treasury);
    assert!(!profile.active);

    // Once the fleet is operational again the pending change applies normally.
    client.reactivate_fleet(&owner, &fleet_id);
    client.confirm_fleet_treasury_update(&fleet_id);
    assert_eq!(client.get_fleet(&fleet_id).treasury, new_treasury);
}

#[test]
fn test_reactivate_fleet_extends_instance_ttl() {
    use soroban_sdk::testutils::Deployer as _;

    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    client.deactivate_fleet(&owner, &fleet_id);

    env.ledger().with_mut(|ledger| {
        ledger.sequence_number += ttl::LEDGER_TTL_EXTEND_TO - 10;
    });
    client.reactivate_fleet(&owner, &fleet_id);

    let instance_ttl = env.deployer().get_contract_instance_ttl(&client.address);
    assert!(
        instance_ttl >= ttl::LEDGER_TTL_THRESHOLD,
        "reactivate_fleet must extend the instance TTL (got {instance_ttl})"
    );
}

// ── Issue #68 tests — add_driver_to_fleet ────────────────────────────────────

#[test]
fn test_add_driver_stores_pending_invite() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Pending));
}

#[test]
fn test_add_driver_emits_driver_invited_event() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));

    let last_event = last_event(&env);

    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "driver_invited"));

    let data: DriverInvitedEvent = DriverInvitedEvent::try_from_val(&env, &last_event.2).unwrap();
    assert_eq!(data.fleet_id, fleet_id);
    assert_eq!(data.driver, driver);
}

#[test]
#[should_panic(expected = "Error(Contract, #5)")]
fn test_add_driver_twice_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    // Second invite to the same driver must panic.
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_add_driver_to_unknown_fleet_panics() {
    let (env, client, _admin) = setup_test();
    let caller = Address::generate(&env);
    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&caller, &999, &driver, &no_co_signers(&env));
}

// ── Issue #109 tests — cancel_invite ──────────────────────────────────────────

#[test]
fn test_cancel_invite_allows_immediate_reinvite() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.cancel_invite(&owner, &fleet_id, &driver, &no_co_signers(&env));

    // Issue #440: cancellation preserves the record as a terminal `Removed`
    // state rather than deleting it, matching remove_driver_from_fleet.
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Removed)
    );

    // Re-inviting immediately afterward must succeed (Removed is re-invitable).
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Pending));
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn test_cancel_invite_non_signer_is_rejected() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));

    let attacker = Address::generate(&env);
    client.cancel_invite(&attacker, &fleet_id, &driver, &no_co_signers(&env));
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_cancel_invite_with_no_invite_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.cancel_invite(&owner, &fleet_id, &driver, &no_co_signers(&env));
}

#[test]
#[should_panic(expected = "Error(Contract, #7)")]
fn test_cancel_invite_on_active_driver_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    client.cancel_invite(&owner, &fleet_id, &driver, &no_co_signers(&env));
}

// Issue #74 — Fleet Owner Authorization ─────────────────────────────────────

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn test_add_driver_non_owner_is_rejected() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);

    let attacker = Address::generate(&env);
    let driver = Address::generate(&env);
    // attacker is not the fleet owner — must panic with Unauthorized.
    client.add_driver_to_fleet(&attacker, &fleet_id, &driver, &no_co_signers(&env));
}

#[test]
fn test_add_driver_only_owner_can_invite() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    // Fleet owner successfully invites a driver.
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Pending)
    );
}

// ── Issue #69 tests — accept_fleet_invite ────────────────────────────────────

#[test]
fn test_accept_invite_promotes_driver_to_active() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Active));
}

#[test]
fn test_accept_invite_increments_active_driver_count() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver_a, &no_co_signers(&env));
    client.add_driver_to_fleet(&owner, &fleet_id, &driver_b, &no_co_signers(&env));

    client.accept_fleet_invite(&fleet_id, &driver_a);
    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.total_active_drivers, 1);

    client.accept_fleet_invite(&fleet_id, &driver_b);
    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.total_active_drivers, 2);
}

#[test]
fn test_accept_invite_emits_event() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    let last_event = last_event(&env);

    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "invite_accepted"));
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_accept_invite_without_prior_invite_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    // No invite was sent — must panic.
    client.accept_fleet_invite(&fleet_id, &driver);
}

#[test]
#[should_panic(expected = "Error(Contract, #7)")]
fn test_accept_invite_twice_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);
    // Accepting again must panic.
    client.accept_fleet_invite(&fleet_id, &driver);
}

// ── Issue #70 tests — remove_driver_from_fleet ───────────────────────────────

#[test]
fn test_remove_active_driver_decrements_count() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    // Owner removes the driver.
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.total_active_drivers, 0);

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Removed));
}

#[test]
fn test_remove_pending_driver_does_not_affect_active_count() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    // Driver has NOT accepted — still Pending.

    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.total_active_drivers, 0);

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Removed));
}

#[test]
fn test_driver_can_remove_themselves() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    // Driver removes themselves (caller == driver).
    client.remove_driver_from_fleet(&fleet_id, &driver, &driver, &no_co_signers(&env));

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Removed));
}

#[test]
fn test_remove_driver_emits_event() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));

    let last_event = last_event(&env);

    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "driver_removed"));
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_remove_driver_unknown_fleet_panics() {
    let (env, client, _admin) = setup_test();
    let caller = Address::generate(&env);
    let driver = Address::generate(&env);
    client.remove_driver_from_fleet(&999, &caller, &driver, &no_co_signers(&env));
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_remove_driver_not_in_fleet_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    // Driver was never invited — must panic.
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn test_remove_driver_unauthorized_caller_panics() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));

    let random_caller = Address::generate(&env);
    // random_caller is neither owner nor driver — must panic.
    client.remove_driver_from_fleet(&fleet_id, &random_caller, &driver, &no_co_signers(&env));
}

// ── Issue #75 tests — Fleet Roster Management ────────────────────────────────

#[test]
fn test_roster_full_lifecycle_add_accept_remove() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);

    // Add: driver starts as Pending.
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Pending)
    );

    // Accept: driver transitions to Active, count increments.
    client.accept_fleet_invite(&fleet_id, &driver);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Active)
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 1);
    assert_eq!(
        client.get_fleet_roster(&fleet_id, &0u32, &100u32).drivers,
        soroban_sdk::vec![&env, driver.clone()]
    );

    // Remove: record deleted, count decrements.
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Removed)
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 0);
    assert!(client
        .get_fleet_roster(&fleet_id, &0u32, &100u32)
        .drivers
        .is_empty());
}

#[test]
fn test_roster_multiple_drivers_independent_states() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);
    let driver_c = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver_a, &no_co_signers(&env));
    client.add_driver_to_fleet(&owner, &fleet_id, &driver_b, &no_co_signers(&env));
    client.add_driver_to_fleet(&owner, &fleet_id, &driver_c, &no_co_signers(&env));

    // Accept only a and b.
    client.accept_fleet_invite(&fleet_id, &driver_a);
    client.accept_fleet_invite(&fleet_id, &driver_b);

    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 2);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver_c),
        Some(DriverFleetStatus::Pending)
    );

    // Remove driver_a; driver_b and driver_c unaffected.
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver_a, &no_co_signers(&env));
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 1);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver_b),
        Some(DriverFleetStatus::Active)
    );
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver_c),
        Some(DriverFleetStatus::Pending)
    );
}

#[test]
fn test_roster_driver_can_leave_voluntarily() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    // Driver removes themselves.
    client.remove_driver_from_fleet(&fleet_id, &driver, &driver, &no_co_signers(&env));

    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Removed)
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 0);
}

#[test]
fn test_roster_empty_for_unknown_fleet() {
    let (_env, client, _admin) = setup_test();
    let unknown_fleet_id = 999;

    assert!(client
        .get_fleet_roster(&unknown_fleet_id, &0u32, &100u32)
        .drivers
        .is_empty());
}

#[test]
fn test_cancelled_invite_is_not_in_roster() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.cancel_invite(&owner, &fleet_id, &driver, &no_co_signers(&env));

    assert!(client
        .get_fleet_roster(&fleet_id, &0u32, &100u32)
        .drivers
        .is_empty());
    // Issue #440: the invite record is preserved as a terminal `Removed`
    // state rather than being deleted, so cancelled invites remain auditable.
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Removed)
    );
}

#[test]
fn test_roster_re_invite_after_removal() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));

    // Should be possible to invite the same driver again after removal.
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Pending)
    );
}

// ── Issue #76 tests — Treasury Routing Logic ─────────────────────────────────

#[test]
fn test_get_payout_address_returns_treasury_for_active_driver() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    let payout = client.get_payout_address(&driver, &fleet_id);
    assert_eq!(payout, treasury);
}

#[test]
fn test_get_payout_address_returns_driver_when_not_in_fleet() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    // Driver has no record in the fleet.
    let payout = client.get_payout_address(&driver, &fleet_id);
    assert_eq!(payout, driver);
}

#[test]
fn test_get_payout_address_returns_driver_for_pending_invite() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    // Invite is Pending — not yet accepted.

    let payout = client.get_payout_address(&driver, &fleet_id);
    assert_eq!(payout, driver);
}

#[test]
fn test_get_payout_address_returns_driver_after_removal() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);
    client.remove_driver_from_fleet(&fleet_id, &owner, &driver, &no_co_signers(&env));

    // After removal the driver should receive their own address.
    let payout = client.get_payout_address(&driver, &fleet_id);
    assert_eq!(payout, driver);
}

#[test]
fn test_get_payout_address_falls_back_when_fleet_profile_is_missing() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    env.as_contract(&client.address, || {
        env.storage().persistent().remove(&DataKey::Fleet(fleet_id));
    });

    assert_eq!(client.get_payout_address(&driver, &fleet_id), driver);
    let last_event = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic, Symbol::new(&env, "payout_routing_fallback"));
    let event: PayoutRoutingFallbackEvent =
        PayoutRoutingFallbackEvent::try_from_val(&env, &last_event.2).unwrap();
    assert_eq!(event.fleet_id, fleet_id);
    assert_eq!(event.driver, driver);
}

/// Regression: an *inactive* (deactivated) fleet profile is a routing
/// fallback too, and must publish `payout_routing_fallback` just like the
/// missing-profile case above — previously it returned the driver address
/// silently.
#[test]
fn test_get_payout_address_falls_back_when_fleet_is_deactivated() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    client.deactivate_fleet(&owner, &fleet_id);
    assert!(!client.get_fleet(&fleet_id).active);

    // The driver is still an active fleet member, but the fleet itself is
    // inactive, so payouts fall back to the driver — with the event emitted.
    assert_eq!(client.get_payout_address(&driver, &fleet_id), driver);
    let last_event = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic, Symbol::new(&env, "payout_routing_fallback"));
    let event: PayoutRoutingFallbackEvent =
        PayoutRoutingFallbackEvent::try_from_val(&env, &last_event.2).unwrap();
    assert_eq!(event.fleet_id, fleet_id);
    assert_eq!(event.driver, driver);
}

// ── Issue #110 tests — set_identity_contract coverage ─────────────────────────

#[test]
fn test_set_identity_contract_admin_success() {
    let (env, client, admin) = setup_test();

    let identity_id = env.register(IdentityReputationContract, ());
    client.set_identity_contract(&admin, &identity_id);
    assert_eq!(client.get_identity_contract(), None);
    assert_eq!(
        client.get_pending_identity_contract().unwrap().address,
        identity_id
    );

    let too_early = client.try_confirm_identity_contract();
    assert!(too_early.is_err());
    advance_peer_contract_change_timelock(&env);
    client.confirm_identity_contract();

    let stored: Address = env.as_contract(&client.address, || {
        env.storage()
            .instance()
            .get(&DataKey::IdentityContract)
            .unwrap()
    });
    assert_eq!(stored, identity_id);
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn test_set_identity_contract_unauthorized_caller_panics() {
    let (env, client, _admin) = setup_test();

    let identity_id = env.register(IdentityReputationContract, ());
    let not_admin = Address::generate(&env);
    client.set_identity_contract(&not_admin, &identity_id);
}

// ── Issue #73 tests — register_fleet with identity contract ──────────────────

#[test]
fn test_register_fleet_twice_same_owner_with_identity_contract() {
    let (env, client, admin) = setup_test();

    let identity_id = env.register(IdentityReputationContract, ());
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_id);

    client.set_identity_contract(&admin, &identity_id);
    advance_peer_contract_change_timelock(&env);
    client.confirm_identity_contract();

    let owner = Address::generate(&env);
    let treasury_a = Address::generate(&env);
    let treasury_b = Address::generate(&env);

    let fleet_id_a = client.register_fleet(&owner, &treasury_a);
    assert_eq!(fleet_id_a, 1);
    assert_eq!(client.get_fleet(&fleet_id_a).owner, owner);

    let fleet_id_b = client.register_fleet(&owner, &treasury_b);
    assert_eq!(fleet_id_b, 2);
    assert_eq!(client.get_fleet(&fleet_id_b).owner, owner);

    assert!(identity_client.has_driver_profile(&owner));
}

#[test]
fn test_register_fleet_for_existing_driver_succeeds() {
    let (env, client, admin) = setup_test();

    let identity_id = env.register(IdentityReputationContract, ());
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_id);

    client.set_identity_contract(&admin, &identity_id);
    advance_peer_contract_change_timelock(&env);
    client.confirm_identity_contract();

    let owner = Address::generate(&env);
    identity_client.register_driver(&owner);

    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);
    assert_eq!(fleet_id, 1);
    assert!(identity_client.has_driver_profile(&owner));
}

#[test]
fn test_get_payout_address_treasury_updates_are_reflected_after_confirmation() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _old_treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    let new_treasury = Address::generate(&env);
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + TREASURY_CHANGE_TIMELOCK_SECONDS);
    client.confirm_fleet_treasury_update(&fleet_id);

    let payout = client.get_payout_address(&driver, &fleet_id);
    assert_eq!(payout, new_treasury);
}

#[test]
fn test_get_payout_address_uses_old_treasury_during_timelock_delay() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, old_treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    let new_treasury = Address::generate(&env);
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));

    // Still within the timelock delay — payouts must keep routing to the
    // old treasury until the change is confirmed.
    let payout = client.get_payout_address(&driver, &fleet_id);
    assert_eq!(payout, old_treasury);
}

#[test]
fn test_get_payout_address_multiple_drivers_same_fleet() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);

    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);
    let driver_c = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver_a, &no_co_signers(&env));
    client.add_driver_to_fleet(&owner, &fleet_id, &driver_b, &no_co_signers(&env));
    client.add_driver_to_fleet(&owner, &fleet_id, &driver_c, &no_co_signers(&env));

    // Only a and b accept; c stays pending.
    client.accept_fleet_invite(&fleet_id, &driver_a);
    client.accept_fleet_invite(&fleet_id, &driver_b);

    assert_eq!(client.get_payout_address(&driver_a, &fleet_id), treasury);
    assert_eq!(client.get_payout_address(&driver_b, &fleet_id), treasury);
    assert_eq!(client.get_payout_address(&driver_c, &fleet_id), driver_c);
}

// ── Issue #71 multi-signature tests ───────────────────────────────────────────

#[test]
fn test_single_owner_fleet_is_backward_compatible() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.signers.len(), 1u32);
    assert_eq!(profile.signature_threshold, 1u32);

    let (signers, threshold) = client.get_fleet_signers(&fleet_id);
    assert_eq!(signers.len(), 1u32);
    assert_eq!(threshold, 1u32);
}

#[test]
fn test_configure_signers_adds_multiple_signers() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let signer2 = Address::generate(&env);
    let signer3 = Address::generate(&env);

    let mut new_signers = soroban_sdk::Vec::new(&env);
    new_signers.push_back(owner.clone());
    new_signers.push_back(signer2.clone());
    new_signers.push_back(signer3.clone());

    client.configure_signers(&owner, &fleet_id, &new_signers, &2u32, &soroban_sdk::Vec::new(&env));

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.signers.len(), 3u32);
    assert_eq!(profile.signature_threshold, 2u32);
}

#[test]
fn test_signer_threshold_is_enforced_for_fleet_actions() {
    // This test previously only asserted the *negative* case (a lone
    // signer's authorization fails to meet threshold 2) and passed even
    // though `require_signer_threshold`'s counting loop broke after the
    // first matching signer — meaning threshold 2+ could never be
    // satisfied by *any* call, a structural bug the negative-only
    // assertions could never have caught. It now also asserts the
    // positive case: supplying the required co-signer meets the threshold
    // and the action actually succeeds.
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);
    let pending_driver = Address::generate(&env);
    let active_driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &pending_driver, &no_co_signers(&env));
    client.add_driver_to_fleet(&owner, &fleet_id, &active_driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &active_driver);

    let signer2 = Address::generate(&env);
    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &soroban_sdk::Vec::new(&env));

    let mut co_signer2 = soroban_sdk::Vec::new(&env);
    co_signer2.push_back(signer2.clone());

    // Negative case: the primary caller alone does not meet threshold 2.
    let new_treasury = Address::generate(&env);
    assert!(client
        .try_update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env))
        .is_err());
    assert!(client
        .try_add_driver_to_fleet(
            &owner,
            &fleet_id,
            &Address::generate(&env),
            &no_co_signers(&env)
        )
        .is_err());
    assert!(client
        .try_cancel_invite(&owner, &fleet_id, &pending_driver, &no_co_signers(&env))
        .is_err());
    assert!(client
        .try_remove_driver_from_fleet(&fleet_id, &owner, &active_driver, &no_co_signers(&env))
        .is_err());

    // Positive case: supplying `signer2` as a co-signer meets threshold 2
    // and every action succeeds. Before the fix this was unreachable for
    // *any* input, since the signer-counting loop broke after the first
    // match and could never count past one.
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &co_signer2);
    let pending = client.get_pending_treasury_update(&fleet_id).unwrap();
    assert_eq!(pending.treasury, new_treasury);

    let new_driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &new_driver, &co_signer2);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &new_driver),
        Some(DriverFleetStatus::Pending)
    );

    client.cancel_invite(&owner, &fleet_id, &pending_driver, &co_signer2);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &pending_driver),
        Some(DriverFleetStatus::Removed)
    );

    client.remove_driver_from_fleet(&fleet_id, &owner, &active_driver, &co_signer2);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &active_driver),
        Some(DriverFleetStatus::Removed)
    );
}

/// A co-signer who is authorized but not one of the fleet's configured
/// signers contributes nothing to the threshold count, and duplicate
/// addresses (the same co-signer repeated, or the primary caller repeated
/// in `co_signers`) are only counted once — neither can be used to
/// artificially inflate the count past the number of distinct real signers.
#[test]
fn test_signer_threshold_ignores_unconfigured_and_duplicate_signers() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let signer2 = Address::generate(&env);
    let outsider = Address::generate(&env);
    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &soroban_sdk::Vec::new(&env));

    // Duplicating `owner` in co_signers must not double-count them.
    let mut duplicate_owner = soroban_sdk::Vec::new(&env);
    duplicate_owner.push_back(owner.clone());
    duplicate_owner.push_back(owner.clone());
    let new_treasury = Address::generate(&env);
    assert!(client
        .try_update_fleet_treasury(&owner, &fleet_id, &new_treasury, &duplicate_owner)
        .is_err());

    // An address not in `profile.signers` must not count toward the threshold.
    let mut unconfigured = soroban_sdk::Vec::new(&env);
    unconfigured.push_back(outsider);
    assert!(client
        .try_update_fleet_treasury(&owner, &fleet_id, &new_treasury, &unconfigured)
        .is_err());

    // The real second signer still works.
    let mut real_co_signer = soroban_sdk::Vec::new(&env);
    real_co_signer.push_back(signer2);
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &real_co_signer);
    assert_eq!(
        client
            .get_pending_treasury_update(&fleet_id)
            .unwrap()
            .treasury,
        new_treasury
    );
}

#[test]
fn test_configure_signers_requires_threshold() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let signer2 = Address::generate(&env);
    let signer3 = Address::generate(&env);

    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    signers.push_back(signer3.clone());

    // Initially threshold is 1 (default for owner). Set it to 2.
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &soroban_sdk::Vec::new(&env));

    let mut new_signers = soroban_sdk::Vec::new(&env);
    new_signers.push_back(owner.clone());

    // Fails without co-signers
    let result = client.try_configure_signers(&owner, &fleet_id, &new_signers, &1u32, &soroban_sdk::Vec::new(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected threshold error"),
    }

    // Succeeds with co-signers
    let mut co_signers = soroban_sdk::Vec::new(&env);
    co_signers.push_back(signer2.clone());
    client.configure_signers(&owner, &fleet_id, &new_signers, &1u32, &co_signers);
    
    assert_eq!(client.get_fleet_signers(&fleet_id).0.len(), 1);
}

#[test]
fn test_configure_signers_unauthorized_not_owner() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let attacker = Address::generate(&env);
    let signer2 = Address::generate(&env);

    let mut new_signers = soroban_sdk::Vec::new(&env);
    new_signers.push_back(owner.clone());
    new_signers.push_back(signer2.clone());

    let result = client.try_configure_signers(&attacker, &fleet_id, &new_signers, &2u32, &soroban_sdk::Vec::new(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_update_fleet_treasury_with_authorized_signer() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let new_treasury = Address::generate(&env);
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &no_co_signers(&env));

    // update_fleet_treasury only proposes the change (Issue #70 timelock);
    // it must be confirmed after the timelock elapses to actually apply.
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + TREASURY_CHANGE_TIMELOCK_SECONDS);
    client.confirm_fleet_treasury_update(&fleet_id);

    let profile = client.get_fleet(&fleet_id);
    assert_eq!(profile.treasury, new_treasury);
}

#[test]
fn test_update_fleet_treasury_unauthorized_not_signer() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let attacker = Address::generate(&env);
    let new_treasury = Address::generate(&env);

    let result =
        client.try_update_fleet_treasury(&attacker, &fleet_id, &new_treasury, &no_co_signers(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_add_driver_authorized_signer_allowed() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let signer2 = Address::generate(&env);
    let mut new_signers = soroban_sdk::Vec::new(&env);
    new_signers.push_back(owner.clone());
    new_signers.push_back(signer2.clone());

    client.configure_signers(&owner, &fleet_id, &new_signers, &1u32, &soroban_sdk::Vec::new(&env));

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&signer2, &fleet_id, &driver, &no_co_signers(&env));

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Pending));
}

#[test]
fn test_configure_signers_rejects_invalid_threshold() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);
    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());

    let result = client.try_configure_signers(&owner, &fleet_id, &signers, &2u32, &soroban_sdk::Vec::new(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration"),
    }
}

#[test]
fn test_configure_signers_rejects_duplicate_addresses() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let signer_b = Address::generate(&env);

    let mut duplicate_signers = soroban_sdk::Vec::new(&env);
    duplicate_signers.push_back(owner.clone());
    duplicate_signers.push_back(owner.clone());
    duplicate_signers.push_back(signer_b);

    let result = client.try_configure_signers(
        &owner,
        &fleet_id,
        &duplicate_signers,
        &3u32,
        &soroban_sdk::Vec::new(&env),
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration for duplicate signers"),
    }

    let (signers, threshold) = client.get_fleet_signers(&fleet_id);
    assert_eq!(signers.len(), 1);
    assert_eq!(signers.get(0).unwrap(), owner);
    assert_eq!(threshold, 1);
}

#[test]
fn test_configure_signers_rejects_zero_threshold() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);
    let signers = soroban_sdk::Vec::new(&env);

    let result = client.try_configure_signers(&owner, &fleet_id, &signers, &0u32, &soroban_sdk::Vec::new(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration"),
    }
}

/// Issue #463: a signer vector larger than `MAX_SIGNERS_PER_FLEET` must be
/// cleanly rejected so a `FleetProfile` can never be stored in a state that
/// exceeds Soroban's deserialization budget and bricks the fleet.
#[test]
fn test_configure_signers_rejects_oversized_signer_vector() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    // Exactly at the cap is accepted.
    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    while signers.len() < MAX_SIGNERS_PER_FLEET {
        signers.push_back(Address::generate(&env));
    }
    client.configure_signers(&owner, &fleet_id, &signers, &1u32, &soroban_sdk::Vec::new(&env));
    assert_eq!(
        client.get_fleet_signers(&fleet_id).0.len(),
        MAX_SIGNERS_PER_FLEET
    );

    // One address over the cap is cleanly rejected as invalid configuration.
    signers.push_back(Address::generate(&env));
    let result = client.try_configure_signers(&owner, &fleet_id, &signers, &1u32, &soroban_sdk::Vec::new(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration"),
    }

    // The stored signer set is left untouched by the rejected call.
    assert_eq!(
        client.get_fleet_signers(&fleet_id).0.len(),
        MAX_SIGNERS_PER_FLEET
    );
}

#[test]
fn test_add_driver_unauthorized_not_signer() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let attacker = Address::generate(&env);
    let driver = Address::generate(&env);

    let result =
        client.try_add_driver_to_fleet(&attacker, &fleet_id, &driver, &no_co_signers(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_remove_driver_by_authorized_signer() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let signer2 = Address::generate(&env);
    let mut new_signers = soroban_sdk::Vec::new(&env);
    new_signers.push_back(owner.clone());
    new_signers.push_back(signer2.clone());

    client.configure_signers(&owner, &fleet_id, &new_signers, &1u32, &soroban_sdk::Vec::new(&env));

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    client.remove_driver_from_fleet(&fleet_id, &signer2, &driver, &no_co_signers(&env));

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Removed));
}

#[test]
fn test_remove_driver_not_signer_but_is_driver() {
    let (env, client, _admin) = setup_test();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_id = client.register_fleet(&owner, &treasury);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    client.remove_driver_from_fleet(&fleet_id, &driver, &driver, &no_co_signers(&env));

    let status = client.get_driver_fleet_status(&fleet_id, &driver);
    assert_eq!(status, Some(DriverFleetStatus::Removed));
}

#[test]
fn test_driver_self_removal_removes_them_from_signers() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(driver.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &1u32, &no_co_signers(&env));

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);
    client.remove_driver_from_fleet(&fleet_id, &driver, &driver, &no_co_signers(&env));

    let (remaining_signers, threshold) = client.get_fleet_signers(&fleet_id);
    assert_eq!(remaining_signers, soroban_sdk::vec![&env, owner]);
    assert_eq!(threshold, 1);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Removed)
    );
}

#[test]
fn test_driver_cannot_self_remove_if_signer_threshold_would_be_invalid() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(driver.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &no_co_signers(&env));

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    let result =
        client.try_remove_driver_from_fleet(&fleet_id, &driver, &driver, &no_co_signers(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration"),
    }

    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Active)
    );
    assert_eq!(client.get_fleet_signers(&fleet_id).0, signers);
}

// ── Cross-contract integration tests ──────────────────────────────────────────

/// Issue #12 regression test: `get_payout_address` existing in isolation
/// doesn't prove `escrow_contract::release_escrow` actually routes an active
/// fleet driver's payout through the fleet treasury instead of paying the
/// driver directly. This wires real escrow_contract + fleet_management_contract
/// together and asserts the treasury (not the driver) receives the funds.
#[test]
fn test_escrow_payout_routes_through_fleet_treasury() {
    use soroban_sdk::token::{Client as TokenClient, StellarAssetClient};

    let env = Env::default();
    env.mock_all_auths();

    let fleet_contract_id = env.register(FleetManagementContract, ());
    let fleet_client = FleetManagementContractClient::new(&env, &fleet_contract_id);
    let fleet_admin = Address::generate(&env);
    fleet_client.init(&fleet_admin);

    let escrow_contract_id = env.register(EscrowContract, ());
    let escrow_client = escrow_contract::EscrowContractClient::new(&env, &escrow_contract_id);
    let escrow_admin = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(escrow_admin.clone())
        .address();

    escrow_client.init(&escrow_admin, &token, &0);
    escrow_client.set_fleet_management_contract(&escrow_admin, &fleet_contract_id);

    let fleet_owner = Address::generate(&env);
    let fleet_treasury = Address::generate(&env);
    let fleet_id = fleet_client.register_fleet(&fleet_owner, &fleet_treasury);

    let driver = Address::generate(&env);
    fleet_client.add_driver_to_fleet(&fleet_owner, &fleet_id, &driver, &no_co_signers(&env));
    fleet_client.accept_fleet_invite(&fleet_id, &driver);
    assert_eq!(
        fleet_client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Active)
    );
    assert_eq!(
        fleet_client.get_payout_address(&driver, &fleet_id),
        fleet_treasury
    );

    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    StellarAssetClient::new(&env, &token).mint(&sender, &1000);

    escrow_client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &42u64,
        &token,
        &1000,
        &Some(fleet_id),
    );
    escrow_client.release_escrow(&recipient, &42u64);

    let token_client = TokenClient::new(&env, &token);
    assert_eq!(token_client.balance(&fleet_treasury), 1000);
    assert_eq!(token_client.balance(&driver), 0);
}

/// Full protocol happy path using the real delivery, escrow, identity, and
/// fleet contracts. Delivery creation and escrow funding are separate calls;
/// the remaining lifecycle calls exercise their cross-contract integrations.
#[test]
fn test_full_protocol_happy_path() {
    use soroban_sdk::token::{Client as TokenClient, StellarAssetClient};

    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();

    let escrow_id = env.register(EscrowContract, ());
    let escrow = escrow_contract::EscrowContractClient::new(&env, &escrow_id);
    escrow.init(&admin, &token, &250);

    let fleet_id = env.register(FleetManagementContract, ());
    let fleet = FleetManagementContractClient::new(&env, &fleet_id);
    fleet.init(&admin);
    fleet.set_escrow_contract(&admin, &escrow_id);
    advance_peer_contract_change_timelock(&env);
    fleet.confirm_escrow_contract();

    let delivery_id = env.register(DeliveryContract, ());
    let delivery = delivery_contract::DeliveryContractClient::new(&env, &delivery_id);
    delivery.init(&admin, &escrow_id);

    let dispute_id = Address::generate(&env);
    let identity_id = env.register(IdentityReputationContract, ());
    let identity =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_id);
    identity.init(&admin, &delivery_id, &dispute_id);
    delivery.set_identity_reputation_contract(&admin, &identity_id);
    fleet.set_identity_contract(&admin, &identity_id);
    advance_peer_contract_change_timelock(&env);
    fleet.confirm_identity_contract();

    let owner = Address::generate(&env);
    let treasury = Address::generate(&env);
    let fleet_record_id = fleet.register_fleet(&owner, &treasury);
    let driver = Address::generate(&env);
    identity.register_driver(&driver);
    fleet.add_driver_to_fleet(&owner, &fleet_record_id, &driver, &no_co_signers(&env));
    fleet.accept_fleet_invite(&fleet_record_id, &driver);

    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let metadata = DeliveryMetadata {
        delivery_id: 0,
        origin: soroban_sdk::String::from_str(&env, "Origin"),
        destination: soroban_sdk::String::from_str(&env, "Destination"),
        cargo_description: CargoDescriptor {
            weight_grams: 100,
            category: CargoCategory::General,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 86400,
    };
    let delivery_record_id = delivery.create_delivery(&sender, &recipient, &metadata);
    assert_eq!(delivery_record_id, 1u64);

    StellarAssetClient::new(&env, &token).mint(&sender, &1000);
    escrow.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(delivery_record_id),
        &token,
        &1000,
        &Some(fleet_record_id),
    );

    delivery.assign_driver(&driver, &delivery_record_id, &driver);
    delivery.mark_in_transit(&driver, &delivery_record_id);
    delivery.confirm_delivery(&recipient, &delivery_record_id);

    let confirmed = delivery.get_delivery(&delivery_record_id);
    assert_eq!(confirmed.status, DeliveryStatus::Delivered);
    assert_eq!(escrow.get_escrow(&1u64).status, EscrowStatus::Holdback);

    let profile = identity.get_driver_profile(&driver);
    assert_eq!(profile.deliveries_completed, 1);
    assert_eq!(profile.reputation_score, 55);

    escrow.release_holdback_escrow(&recipient, &1u64);
    assert_eq!(escrow.get_escrow(&1u64).status, EscrowStatus::Released);

    let token_client = TokenClient::new(&env, &token);
    assert_eq!(token_client.balance(&treasury), 750);
    assert_eq!(token_client.balance(&admin), 250);
    assert_eq!(token_client.balance(&driver), 0);
    assert_eq!(token_client.balance(&escrow_id), 0);
}

// ── Issue #108 tests — deactivate_fleet ───────────────────────────────────────

#[test]
fn test_owner_can_deactivate_fleet() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    client.deactivate_fleet(&owner, &fleet_id);

    let profile = client.get_fleet(&fleet_id);
    assert!(!profile.active);
}

#[test]
fn test_admin_can_deactivate_fleet() {
    let (env, client, admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);

    client.deactivate_fleet(&admin, &fleet_id);

    let profile = client.get_fleet(&fleet_id);
    assert!(!profile.active);
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn test_deactivate_fleet_rejects_unauthorized_caller() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);
    let stranger = Address::generate(&env);

    client.deactivate_fleet(&stranger, &fleet_id);
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_deactivate_fleet_rejects_unknown_fleet() {
    let (env, client, _admin) = setup_test();
    let owner = Address::generate(&env);

    client.deactivate_fleet(&owner, &999);
}

#[test]
fn test_deactivate_fleet_emits_event() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    client.deactivate_fleet(&owner, &fleet_id);

    let last_event = last_event(&env);
    let topic0: Symbol = Symbol::try_from_val(&env, &last_event.1.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "fleet_deactivated"));
}

#[test]
#[should_panic(expected = "Error(Contract, #10)")]
fn test_add_driver_to_fleet_rejects_invite_on_deactivated_fleet() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.deactivate_fleet(&owner, &fleet_id);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
}

/// Issue #456: an invite issued before deactivation must not remain
/// acceptable afterwards — accepting it would transition the driver to
/// `Active` and inflate `total_active_drivers` on a shut-down fleet.
#[test]
#[should_panic(expected = "Error(Contract, #10)")]
fn test_accept_fleet_invite_rejects_deactivated_fleet() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.deactivate_fleet(&owner, &fleet_id);
    client.accept_fleet_invite(&fleet_id, &driver);
}

#[test]
fn test_accept_fleet_invite_after_deactivation_leaves_roster_unchanged() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.deactivate_fleet(&owner, &fleet_id);

    assert!(client
        .try_accept_fleet_invite(&fleet_id, &driver)
        .is_err());

    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 0);
    assert!(client
        .get_fleet_roster(&fleet_id, &0u32, &10u32)
        .drivers
        .is_empty());
}

/// A reactivated fleet accepts its outstanding invite again.
#[test]
fn test_accept_fleet_invite_works_after_reactivation() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.deactivate_fleet(&owner, &fleet_id);
    client.reactivate_fleet(&owner, &fleet_id);

    client.accept_fleet_invite(&fleet_id, &driver);

    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 1);
}

#[test]
fn test_get_payout_address_falls_back_to_driver_after_deactivation() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    // Active driver in an active fleet routes to the treasury.
    assert_eq!(client.get_payout_address(&driver, &fleet_id), treasury);

    // Once the fleet is deactivated, payouts fall back to the driver's own address.
    client.deactivate_fleet(&owner, &fleet_id);
    assert_eq!(client.get_payout_address(&driver, &fleet_id), driver);
}

// ── Issue #442 — paginated roster enumeration ────────────────────────────────

/// Fill a fleet's active roster with `count` generated drivers, returning them
/// in roster index order.
fn fill_roster(
    env: &Env,
    client: &FleetManagementContractClient,
    fleet_id: &u64,
    owner: &Address,
    count: u32,
) -> std::vec::Vec<Address> {
    let mut drivers = std::vec::Vec::new();
    for _ in 0..count {
        let driver = Address::generate(env);
        client.add_driver_to_fleet(owner, fleet_id, &driver, &no_co_signers(env));
        client.accept_fleet_invite(fleet_id, &driver);
        drivers.push(driver);
    }
    drivers
}

#[test]
fn test_get_fleet_roster_respects_page_limit() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let drivers = fill_roster(&env, &client, &fleet_id, &owner, 5);

    let page = client.get_fleet_roster(&fleet_id, &0u32, &2u32);
    assert_eq!(page.drivers.len(), 2);
    assert_eq!(
        page.drivers,
        soroban_sdk::vec![&env, drivers[0].clone(), drivers[1].clone()]
    );

    // Second page continues where the first stopped.
    let page2 = client.get_fleet_roster(&fleet_id, &2u32, &2u32);
    assert_eq!(page2.drivers.len(), 2);
    assert_eq!(
        page2.drivers,
        soroban_sdk::vec![&env, drivers[2].clone(), drivers[3].clone()]
    );
}

#[test]
fn test_get_fleet_roster_limit_is_capped_at_max_page_size() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    // More active drivers than a single page may return, but few enough to keep
    // the test fast.
    let roster_size = MAX_ROSTER_PAGE_SIZE + 5;
    let drivers = fill_roster(&env, &client, &fleet_id, &owner, roster_size);

    // A caller asking for everything gets at most MAX_ROSTER_PAGE_SIZE entries,
    // which is what keeps this call within Soroban's ledger read-entry limits.
    let oversized = client.get_fleet_roster(&fleet_id, &0u32, &u32::MAX);
    assert_eq!(oversized.drivers.len(), MAX_ROSTER_PAGE_SIZE);
    assert_eq!(oversized.drivers.get(0).unwrap(), drivers[0]);
    assert_eq!(
        oversized.drivers.get(MAX_ROSTER_PAGE_SIZE - 1).unwrap(),
        drivers[MAX_ROSTER_PAGE_SIZE as usize - 1]
    );

    // The next page picks up exactly where the capped page stopped.
    let next = client.get_fleet_roster(&fleet_id, &MAX_ROSTER_PAGE_SIZE, &u32::MAX);
    assert_eq!(next.drivers.len(), roster_size - MAX_ROSTER_PAGE_SIZE);
    assert_eq!(
        next.drivers.get(0).unwrap(),
        drivers[MAX_ROSTER_PAGE_SIZE as usize]
    );
}

#[test]
fn test_get_fleet_roster_offset_past_end_returns_empty() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    fill_roster(&env, &client, &fleet_id, &owner, 2);

    assert!(client
        .get_fleet_roster(&fleet_id, &2u32, &10u32)
        .drivers
        .is_empty());
    assert!(client
        .get_fleet_roster(&fleet_id, &50u32, &10u32)
        .drivers
        .is_empty());
}

#[test]
fn test_get_fleet_roster_limit_beyond_active_count_is_clamped() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let drivers = fill_roster(&env, &client, &fleet_id, &owner, 3);

    let page = client.get_fleet_roster(&fleet_id, &1u32, &100u32);
    assert_eq!(page.drivers.len(), 2);
    assert_eq!(
        page.drivers,
        soroban_sdk::vec![&env, drivers[1].clone(), drivers[2].clone()]
    );
}

// ── Issue #836 — roster generation for consistent multi-page reads ───────────

/// A client paging through the roster must be able to detect that membership
/// changed between page reads: removing a driver swaps the last member into
/// the vacated slot, so the generation returned with each page changes and the
/// client knows to restart enumeration from offset 0.
#[test]
fn test_roster_generation_changes_on_removal_between_page_reads() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let drivers = fill_roster(&env, &client, &fleet_id, &owner, 4);

    // First page of a paged read.
    let page1 = client.get_fleet_roster(&fleet_id, &0u32, &2u32);
    assert_eq!(
        page1.drivers,
        soroban_sdk::vec![&env, drivers[0].clone(), drivers[1].clone()]
    );
    let generation_before = page1.generation;

    // Membership changes mid-enumeration: removing drivers[0] swaps the last
    // member into slot 0, shifting the remaining entries.
    client.remove_driver_from_fleet(&fleet_id, &owner, &drivers[0], &no_co_signers(&env));

    // The next page reports a different generation, so the client can detect
    // that its pages describe different snapshots and restart enumeration.
    let page2 = client.get_fleet_roster(&fleet_id, &2u32, &2u32);
    assert_ne!(page2.generation, generation_before);

    // Restarting enumeration from offset 0 with the new generation yields a
    // consistent snapshot of the current membership.
    let restarted = client.get_fleet_roster(&fleet_id, &0u32, &10u32);
    assert_eq!(restarted.generation, page2.generation);
    assert_eq!(restarted.drivers.len(), 3);
    assert!(!restarted.drivers.contains(&drivers[0]));
}

// ── Issue #837 — non-panicking fleet existence query ─────────────────────────

#[test]
fn test_has_fleet_returns_false_for_unknown_id() {
    let (_env, client, _admin) = setup_test();
    assert!(!client.has_fleet(&999));
}

#[test]
fn test_has_fleet_returns_true_for_active_and_inactive_fleets() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    assert!(client.has_fleet(&fleet_id));

    client.deactivate_fleet(&owner, &fleet_id);
    assert!(!client.get_fleet(&fleet_id).active);
    assert!(client.has_fleet(&fleet_id));
}

#[test]
fn test_has_fleet_distinguishes_empty_roster_from_unknown_fleet() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, _owner, _treasury) = register_fleet(&env, &client);

    // Both an empty existing fleet and an unknown fleet return an empty roster.
    assert!(client
        .get_fleet_roster(&fleet_id, &0u32, &100u32)
        .drivers
        .is_empty());
    assert!(client
        .get_fleet_roster(&999u64, &0u32, &100u32)
        .drivers
        .is_empty());

    // `has_fleet` disambiguates the two cases.
    assert!(client.has_fleet(&fleet_id));
    assert!(!client.has_fleet(&999u64));
}

// ── Issue #451 tests — accept_fleet_invite requires a registered driver ──────

/// Helper: fleet contract wired to a real IdentityReputationContract, plus the
/// identity client so tests can register drivers. The identity contract is
/// `init`-ed because `has_driver_profile` is a pure storage read, but the
/// generated client requires a deployed instance either way.
fn setup_with_identity(
    env: &Env,
    client: &FleetManagementContractClient,
    admin: &Address,
) -> identity_reputation_contract::IdentityReputationContractClient<'static> {
    let identity_id = env.register(IdentityReputationContract, ());
    client.set_identity_contract(admin, &identity_id);
    advance_peer_contract_change_timelock(env);
    client.confirm_identity_contract();
    identity_reputation_contract::IdentityReputationContractClient::new(env, &identity_id)
}

/// Reject unregistered addresses before creating an invitation, since they
/// can never legally complete a delivery and would otherwise occupy a roster
/// slot after acceptance becomes possible.
#[test]
fn test_add_invite_rejected_for_unregistered_driver() {
    let (env, client, admin) = setup_test();
    let identity = setup_with_identity(&env, &client, &admin);

    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let unregistered = Address::generate(&env);
    assert!(!identity.has_driver_profile(&unregistered));

    let result =
        client.try_add_driver_to_fleet(&owner, &fleet_id, &unregistered, &no_co_signers(&env));
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::DriverNotRegistered.into()),
        _ => panic!("Expected FleetError::DriverNotRegistered"),
    }

    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &unregistered),
        None
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 0);
}

/// Once registered, a driver can receive and accept an invitation.
#[test]
fn test_accept_invite_succeeds_once_driver_registers() {
    let (env, client, admin) = setup_test();
    let identity = setup_with_identity(&env, &client, &admin);

    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let driver = Address::generate(&env);

    identity.register_driver(&driver);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Active)
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 1);
}

/// A rejected invitation must leave no trace, and the same address can be
/// invited after registration without an eviction or cleanup transaction.
#[test]
fn test_rejected_invitation_leaves_no_slot_and_can_be_retried() {
    let (env, client, admin) = setup_test();
    let identity = setup_with_identity(&env, &client, &admin);

    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let unregistered = Address::generate(&env);

    let result = client.try_add_driver_to_fleet(
        &owner,
        &fleet_id,
        &unregistered,
        &no_co_signers(&env),
    );
    assert!(result.is_err());

    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &unregistered),
        None
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 0);

    identity.register_driver(&unregistered);
    client.add_driver_to_fleet(&owner, &fleet_id, &unregistered, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &unregistered);
    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &unregistered),
        Some(DriverFleetStatus::Active)
    );
    assert_eq!(client.get_fleet(&fleet_id).total_active_drivers, 1);
}

/// Deployments that never configure an identity contract keep the pre-#451
/// behaviour: accepting an invite is not gated on registration at all.
#[test]
fn test_accept_invite_unrestricted_without_identity_contract() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

    let driver = Address::generate(&env);
    client.add_driver_to_fleet(&owner, &fleet_id, &driver, &no_co_signers(&env));
    client.accept_fleet_invite(&fleet_id, &driver);

    assert_eq!(
        client.get_driver_fleet_status(&fleet_id, &driver),
        Some(DriverFleetStatus::Active)
    );
}

// ── Issue #835 tests — submitted co-signer bound ─────────────────────────────

/// Build a co-signer vector of `len` entries, cycling through `pool` so the
/// vector can be made arbitrarily long without allocating many addresses.
fn co_signers_of_len(
    env: &Env,
    pool: &[Address],
    len: u32,
) -> soroban_sdk::Vec<Address> {
    let mut co_signers = soroban_sdk::Vec::new(env);
    for i in 0..len {
        co_signers.push_back(pool[(i as usize) % pool.len()].clone());
    }
    co_signers
}

/// A submitted co-signer list exactly at the bound is accepted and satisfies
/// the threshold.
#[test]
fn test_co_signers_at_bound_is_accepted() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let signer2 = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &no_co_signers(&env));

    let pool = [signer2.clone()];
    let co_signers = co_signers_of_len(&env, &pool, MAX_CO_SIGNERS_PER_REQUEST);
    assert_eq!(co_signers.len(), MAX_CO_SIGNERS_PER_REQUEST);

    let new_treasury = Address::generate(&env);
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &co_signers);
    assert_eq!(
        client
            .get_pending_treasury_update(&fleet_id)
            .unwrap()
            .treasury,
        new_treasury
    );
}

/// A submitted co-signer list one entry over the bound is rejected with the
/// clear invalid-input error, before any authorization work is performed.
#[test]
fn test_co_signers_over_bound_is_rejected() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let signer2 = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &no_co_signers(&env));

    let pool = [signer2.clone()];
    let co_signers = co_signers_of_len(&env, &pool, MAX_CO_SIGNERS_PER_REQUEST + 1);

    let new_treasury = Address::generate(&env);
    let result =
        client.try_update_fleet_treasury(&owner, &fleet_id, &new_treasury, &co_signers);
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration for oversized co-signer list"),
    }
    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);

    // The bound is enforced before authorization: an unauthorized caller
    // submitting an oversized list still gets the invalid-input error rather
    // than Unauthorized.
    let attacker = Address::generate(&env);
    let result = client.try_update_fleet_treasury(&attacker, &fleet_id, &new_treasury, &co_signers);
    match result {
        Err(Ok(err)) => assert_eq!(err, FleetError::InvalidConfiguration.into()),
        _ => panic!("Expected FleetError::InvalidConfiguration before authorization"),
    }
}

/// Duplicate addresses in the submitted co-signer list are counted only once,
/// so a list padded with repeats cannot satisfy a higher threshold.
#[test]
fn test_co_signers_duplicates_counted_once() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let signer2 = Address::generate(&env);
    let signer3 = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    signers.push_back(signer3.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &3u32, &no_co_signers(&env));

    // `signer2` repeated many times still only counts as one co-signer.
    let pool = [signer2.clone()];
    let duplicates = co_signers_of_len(&env, &pool, MAX_CO_SIGNERS_PER_REQUEST);

    let new_treasury = Address::generate(&env);
    let result =
        client.try_update_fleet_treasury(&owner, &fleet_id, &new_treasury, &duplicates);
    assert!(result.is_err());
    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);

    // Supplying the distinct third signer meets the threshold of 3.
    let mut valid = soroban_sdk::Vec::new(&env);
    valid.push_back(signer2.clone());
    valid.push_back(signer3.clone());
    client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &valid);
    assert_eq!(
        client
            .get_pending_treasury_update(&fleet_id)
            .unwrap()
            .treasury,
        new_treasury
    );
}

/// Nonmember addresses in the submitted co-signer list contribute nothing to
/// the threshold count.
#[test]
fn test_co_signers_nonmembers_contribute_nothing() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let signer2 = Address::generate(&env);

    let mut signers = soroban_sdk::Vec::new(&env);
    signers.push_back(owner.clone());
    signers.push_back(signer2.clone());
    client.configure_signers(&owner, &fleet_id, &signers, &2u32, &no_co_signers(&env));

    let mut outsiders = std::vec::Vec::new();
    for _ in 0..4 {
        outsiders.push(Address::generate(&env));
    }
    let nonmembers = co_signers_of_len(&env, &outsiders, MAX_CO_SIGNERS_PER_REQUEST);

    let new_treasury = Address::generate(&env);
    let result =
        client.try_update_fleet_treasury(&owner, &fleet_id, &new_treasury, &nonmembers);
    assert!(result.is_err());
    assert_eq!(client.get_pending_treasury_update(&fleet_id), None);
}

/// Every valid configured quorum up to `MAX_SIGNERS_PER_FLEET` remains
/// representable and can be satisfied by a submitted co-signer list within the
/// bound.
#[test]
fn test_every_valid_quorum_up_to_max_signers_is_representable() {
    let (env, client, _admin) = setup_test();

    for threshold in 1..=MAX_SIGNERS_PER_FLEET {
        let (fleet_id, owner, _treasury) = register_fleet(&env, &client);

        let mut signers = soroban_sdk::Vec::new(&env);
        signers.push_back(owner.clone());
        while signers.len() < MAX_SIGNERS_PER_FLEET {
            signers.push_back(Address::generate(&env));
        }
        client.configure_signers(
            &owner,
            &fleet_id,
            &signers,
            &threshold,
            &no_co_signers(&env),
        );

        // The primary caller counts as one signer; supply the remaining
        // `threshold - 1` distinct co-signers.
        let mut co_signers = soroban_sdk::Vec::new(&env);
        for i in 1..threshold {
            co_signers.push_back(signers.get(i).unwrap());
        }
        assert!(co_signers.len() <= MAX_CO_SIGNERS_PER_REQUEST);

        let new_treasury = Address::generate(&env);
        client.update_fleet_treasury(&owner, &fleet_id, &new_treasury, &co_signers);
        assert_eq!(
            client
                .get_pending_treasury_update(&fleet_id)
                .unwrap()
                .treasury,
            new_treasury
        );
    }
}

// ── Issues #956 & #957: fleet event compatibility fixtures ───────────────────
//
// Each test below exercises the real contract emission path with
// deterministic inputs, asserts the decoded `Val` shape directly, and prints
// the emitted event's topics and data as base64 Stellar XDR for capture into
// `sdk/typescript/fixtures/events/*.json`. See that directory's README for
// the full regeneration procedure.

/// Prints the most recently emitted event's topics and data as base64 XDR,
/// delimited by machine-parseable markers, for capture into an SDK fixture.
/// Mirrors `delivery_contract/test.rs`'s identically-named helper.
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

/// Issue #956 — `reactivate_fleet` emits `fleet_reactivated` as
/// `shared_types::FleetReactivatedEvent { fleet_id, caller }`.
#[test]
fn fixture_fleet_reactivated_event_xdr() {
    let (env, client, _admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    client.deactivate_fleet(&owner, &fleet_id);
    client.reactivate_fleet(&owner, &fleet_id);
    assert!(client.get_fleet(&fleet_id).active);

    let (_contract, topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "fleet_reactivated"));
    let decoded = FleetReactivatedEvent::try_from_val(&env, &data).unwrap();
    assert_eq!(decoded.fleet_id, fleet_id);
    assert_eq!(decoded.caller, owner);

    print_event_fixture_xdr(&env, "fleet_reactivated.json");
}

/// Issue #957 — `accept_fleet_owner_reassignment` (following an admin
/// proposal via `admin_reassign_fleet_owner`) emits `fleet_owner_reassigned`
/// as `shared_types::FleetOwnerReassignedEvent { fleet_id, admin, old_owner,
/// new_owner }`.
#[test]
fn fixture_fleet_owner_reassigned_event_xdr() {
    let (env, client, admin) = setup_test();
    let (fleet_id, owner, _treasury) = register_fleet(&env, &client);
    let new_owner = Address::generate(&env);

    client.admin_reassign_fleet_owner(&admin, &fleet_id, &new_owner);
    client.accept_fleet_owner_reassignment(&new_owner, &fleet_id);
    assert_eq!(client.get_fleet(&fleet_id).owner, new_owner);

    let (_contract, topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "fleet_owner_reassigned"));
    let decoded = FleetOwnerReassignedEvent::try_from_val(&env, &data).unwrap();
    assert_eq!(decoded.fleet_id, fleet_id);
    assert_eq!(decoded.admin, admin);
    assert_eq!(decoded.old_owner, owner);
    assert_eq!(decoded.new_owner, new_owner);

    print_event_fixture_xdr(&env, "fleet_owner_reassigned.json");
}
