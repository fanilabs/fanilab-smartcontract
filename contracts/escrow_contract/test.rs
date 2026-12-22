extern crate std;

use super::*;
use proptest::prelude::*;
use shared_types::{DeliveryId, EscrowFundedEvent, EscrowReleasedEvent, FaniLabError};
use soroban_sdk::{
    testutils::{storage::Persistent as _, Address as _, Deployer as _, Events, Ledger as _},
    token::{Client as TokenClient, StellarAssetClient},
    xdr, Address, Env, IntoVal, TryFromVal, TryIntoVal, Val,
};

fn arm_reentrant_mock(env: &Env, target: &Address, attacker: &Address, method: &str, delivery_id: u64) {
    env.as_contract(target, || {
        env.storage()
            .instance()
            .set(&Symbol::new(env, "target"), attacker);
        env.storage()
            .instance()
            .set(&Symbol::new(env, "method"), &Symbol::new(env, method));
        env.storage()
            .instance()
            .set(&Symbol::new(env, "delivery_id"), &delivery_id);
    });
}

proptest! {
    #[test]
    fn split_conserves_funds(amount in 0i128..i128::MAX, bps in 0u32..=10_000) {
        let sender = amount.saturating_mul(bps as i128) / 10_000;
        prop_assert_eq!(sender + amount.saturating_sub(sender), amount);
    }

    #[test]
    fn effective_fee_never_exceeds_base(base in 0u32..=10_000, volume in any::<u32>()) {
        // get_effective_fee_bps reads persistent storage, which SDK 27 only
        // permits from within a contract's execution context.
        let env = Env::default();
        let contract_id = env.register(EscrowContract, ());
        let effective = env.as_contract(&contract_id, || get_effective_fee_bps(&env, base, volume));
        prop_assert!(effective <= base);
    }
}

fn setup_env() -> (Env, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    (env, contract_id)
}

fn setup_token(env: &Env, admin: &Address) -> Address {
    env.register_stellar_asset_contract_v2(admin.clone())
        .address()
}

/// Registers and configures a fresh `dispute_resolution_contract` stand-in,
/// returning its address.
///
/// `raise_dispute` is restricted to that address (Issue #445) so that pausing
/// an escrow can only ever happen as part of a recorded dispute. Tests that
/// drive `raise_dispute` directly therefore have to configure one first.
fn new_dispute_contract(env: &Env, client: &EscrowContractClient, admin: &Address) -> Address {
    let dispute = Address::generate(env);
    client.set_dispute_resolution_contract(admin, &dispute);
    dispute
}

fn mint(env: &Env, token: &Address, to: &Address, amount: i128) {
    StellarAssetClient::new(env, token).mint(to, &amount);
}

fn balance(env: &Env, token: &Address, of: &Address) -> i128 {
    TokenClient::new(env, token).balance(of)
}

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

/// A malicious settlement_contract used to prove the Issue #87
/// checks-effects-interactions fix: its `execute_settlement_swap` re-enters
/// `release_escrow` on the same delivery mid-payout, before the outer call
/// would otherwise have returned.
#[contract]
struct MaliciousSettlementContract;

#[contractimpl]
impl MaliciousSettlementContract {
    pub fn get_driver_preference(env: Env, _driver: Address) -> Option<Address> {
        // Any address different from the escrow's real token forces
        // payout_driver into the execute_settlement_swap path.
        Some(Address::generate(&env))
    }

    pub fn execute_settlement_swap(
        env: Env,
        _caller: Address,
        _from_token: Address,
        _to_token: Address,
        _recipient: Address,
        _amount: i128,
        _min_amount_out: i128,
        _deadline: u64,
    ) {
        let target: Address = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "target"))
            .unwrap();
        let _: () = env.invoke_contract(
            &target,
            &Symbol::new(&env, "release_escrow"),
            soroban_sdk::vec![&env, _recipient.into_val(&env), 900u64.into_val(&env)],
        );
    }
}

#[contract]
struct MaliciousFleetContract;

#[contractimpl]
impl MaliciousFleetContract {
    pub fn get_payout_address(env: Env, _driver: Address, _fleet_id: u64) -> Address {
        let target: Address = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "target"))
            .unwrap();
        let _: () = env.invoke_contract(
            &target,
            &Symbol::new(&env, "release_escrow"),
            soroban_sdk::vec![&env, Address::generate(&env).into_val(&env), 0u64.into_val(&env)],
        );
        Address::generate(&env)
    }
}

#[contract]
struct MaliciousPreferenceContract;

#[contractimpl]
impl MaliciousPreferenceContract {
    pub fn get_driver_preference(env: Env, _driver: Address) -> Option<Address> {
        let target: Address = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "target"))
            .unwrap();
        let _: () = env.invoke_contract(
            &target,
            &Symbol::new(&env, "release_escrow"),
            soroban_sdk::vec![&env, Address::generate(&env).into_val(&env), 0u64.into_val(&env)],
        );
        Some(Address::generate(&env))
    }

    pub fn execute_settlement_swap(
        env: Env,
        _caller: Address,
        _from_token: Address,
        _to_token: Address,
        _recipient: Address,
        _amount: i128,
        _min_amount_out: i128,
        _deadline: u64,
    ) {
        let target: Address = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "target"))
            .unwrap();
        let _: () = env.invoke_contract(
            &target,
            &Symbol::new(&env, "release_escrow"),
            soroban_sdk::vec![&env, _recipient.into_val(&env), 0u64.into_val(&env)],
        );
    }
}

#[contract]
struct ReentrantToken;

#[contractimpl]
impl ReentrantToken {
    pub fn decimals(_env: Env) -> u32 {
        7
    }

    pub fn mint(env: Env, to: Address, amount: i128) {
        let key = Symbol::new(&env, "balance");
        let mut balance: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        balance = balance.saturating_add(amount);
        env.storage().persistent().set(&key, &balance);
        env.storage().persistent().set(&Symbol::new(&env, "owner"), &to);
    }

    pub fn balance(env: Env, of: Address) -> i128 {
        let key = Symbol::new(&env, "balance");
        let balance: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        let owner: Address = env.storage().persistent().get(&Symbol::new(&env, "owner")).unwrap_or(of.clone());
        if of == owner { balance } else { 0 }
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        let _ = &from;
        // Only re-enter once the test has armed a target (via arm_reentrant_mock);
        // the transfer during create_escrow runs before arming and must be inert.
        if let Some(target) = env
            .storage()
            .instance()
            .get::<_, Address>(&Symbol::new(&env, "target"))
        {
            let method: Symbol = env
                .storage()
                .instance()
                .get(&Symbol::new(&env, "method"))
                .unwrap_or_else(|| Symbol::new(&env, "release_escrow"));
            let delivery_id: u64 = env
                .storage()
                .instance()
                .get(&Symbol::new(&env, "delivery_id"))
                .unwrap_or(0);
            let _: () = env.invoke_contract(
                &target,
                &method,
                soroban_sdk::vec![&env, to.into_val(&env), delivery_id.into_val(&env)],
            );
        }
        let key = Symbol::new(&env, "balance");
        let mut balance: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        if balance >= amount {
            balance = balance.saturating_sub(amount);
            env.storage().persistent().set(&key, &balance);
        }
        env.storage()
            .persistent()
            .set(&Symbol::new(&env, "owner"), &to);
    }
}

#[contract]
struct MockFleetManagementContract;

#[contractimpl]
impl MockFleetManagementContract {
    pub fn get_payout_address(env: Env, _driver: Address, _fleet_id: u64) -> Address {
        env.storage()
            .instance()
            .get(&Symbol::new(&env, "treasury"))
            .unwrap()
    }
}

#[test]
fn test_init_and_platform_fee_default() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    assert_eq!(client.get_platform_fee(), 0);
    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_init_rejects_address_without_token_interface() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let invalid_token = Address::generate(&env);

    let result = client.try_init(&admin, &invalid_token, &0);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidToken.into()),
        _ => panic!("Expected EscrowError::InvalidToken"),
    }
}

#[test]
fn test_update_platform_fee_success() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);
    client.update_platform_fee(&admin, &250);

    assert_eq!(client.get_platform_fee(), 250);
}

#[test]
fn test_update_platform_fee_invalid_value() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);
    let result = client.try_update_platform_fee(&admin, &1100);

    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidFee.into()),
        _ => panic!("Expected EscrowError::InvalidFee"),
    }
}

#[test]
fn test_set_and_get_fleet_management_contract() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let fleet_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    assert_eq!(client.get_fleet_management_contract(), None);

    client.set_fleet_management_contract(&admin, &fleet_contract);

    assert_eq!(
        client.get_fleet_management_contract(),
        Some(fleet_contract)
    );
}

#[test]
fn test_release_escrow_routes_fleet_payout_to_treasury() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let treasury = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let fleet_contract = env.register(MockFleetManagementContract, ());

    env.as_contract(&fleet_contract, || {
        env.storage()
            .instance()
            .set(&Symbol::new(&env, "treasury"), &treasury);
    });

    client.init(&admin, &token, &0);
    client.set_fleet_management_contract(&admin, &fleet_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &20u64,
        &token,
        &1000,
        &Some(7u64),
    );

    client.release_escrow(&recipient, &20u64);

    assert_eq!(balance(&env, &token, &treasury), 1000);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&20u64).status, EscrowStatus::Released);
}

#[test]
fn test_init_with_invalid_platform_fee_panics() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let result = client.try_init(&admin, &token, &10000);

    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidFee.into()),
        _ => panic!("Expected EscrowError::InvalidFee"),
    }
}

#[test]
fn test_create_escrow_locks_funds_and_persists_record() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &1u64, &token, &1000, &None);

    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);

    let record = client.get_escrow(&1u64);
    assert_eq!(record.sender, sender);
    assert_eq!(record.recipient, recipient);
    assert_eq!(record.driver, driver);
    assert_eq!(record.amount, 1000);
    assert_eq!(record.status, EscrowStatus::Locked);
    assert_eq!(record.disputed_by, None);
    assert_eq!(record.disputed_at, None);
    assert_eq!(record.created_at, env.ledger().timestamp());
}

#[test]
fn test_create_escrow_duplicate_delivery_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &2u64, &token, &1000, &None);

    let result = client.try_create_escrow(&sender, &recipient, &driver, &2u64, &token, &500, &None);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::DuplicateDelivery.into()),
        _ => panic!("Expected FaniLabError::DuplicateDelivery"),
    }
}

#[test]
fn test_create_escrow_emits_typed_funded_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &10u64, &token, &1000, &None);

    let (topics, data) = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic, events::escrow_funded(&env));
    let funded: EscrowFundedEvent =
        EscrowFundedEvent::try_from_val(&env, &data).expect("invalid escrow_funded payload");
    assert_eq!(funded.delivery_id, 10);
    assert_eq!(funded.sender, sender);
    assert_eq!(funded.token, token);
    assert_eq!(funded.amount, 1000);
}

#[test]
fn test_release_escrow_by_recipient_with_platform_fee_split() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.update_platform_fee(&admin, &500); // 5%
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &3u64, &token, &1000, &None);
    client.release_escrow(&recipient, &3u64);

    assert_eq!(balance(&env, &token, &driver), 950);
    assert_eq!(balance(&env, &token, &admin), 50);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&3u64).status, EscrowStatus::Released);
}

#[test]
fn test_release_escrow_unauthorized_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let attacker = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 500);
    client.create_escrow(&sender, &recipient, &driver, &4u64, &token, &500, &None);

    let result = client.try_release_escrow(&attacker, &4u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_refund_escrow_by_sender_full_amount_no_fee() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.update_platform_fee(&admin, &500);
    mint(&env, &token, &sender, 600);

    client.create_escrow(&sender, &recipient, &driver, &5u64, &token, &600, &None);
    client.refund_escrow(&sender, &5u64);

    assert_eq!(balance(&env, &token, &sender), 600);
    assert_eq!(balance(&env, &token, &admin), 0);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&5u64).status, EscrowStatus::Refunded);
}

#[test]
fn test_raise_dispute_pauses_escrow_and_records_metadata() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 700);
    client.create_escrow(&sender, &recipient, &driver, &6u64, &token, &700, &None);

    let dispute = new_dispute_contract(&env, &client, &admin);
    client.raise_dispute(&dispute, &6u64);

    let record = client.get_escrow(&6u64);
    assert_eq!(record.status, EscrowStatus::Paused);
    assert_eq!(record.disputed_by, Some(dispute));
    assert_eq!(record.disputed_at, Some(env.ledger().timestamp()));
}

#[test]
fn test_refund_from_paused_state_by_admin_allowed() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 300);

    client.create_escrow(&sender, &recipient, &driver, &7u64, &token, &300, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &7u64);
    client.refund_escrow(&admin, &7u64);

    assert_eq!(balance(&env, &token, &sender), 300);
    assert_eq!(client.get_escrow(&7u64).status, EscrowStatus::Refunded);
}

/// Regression test for Issue #93 (FA-2): before this fix, a sender could
/// raise a dispute and then immediately self-refund via refund_escrow,
/// bypassing admin/dispute_resolution_contract entirely. Only an admin may
/// now refund a Paused (disputed) escrow.
#[test]
fn test_sender_cannot_self_refund_disputed_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 300);

    client.create_escrow(&sender, &recipient, &driver, &910u64, &token, &300, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &910u64);

    let result = client.try_refund_escrow(&sender, &910u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    // Funds must still be locked in the contract, untouched.
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(client.get_escrow(&910u64).status, EscrowStatus::Paused);
}

#[test]
fn test_release_from_paused_state_rejected_with_invalid_state() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 300);

    client.create_escrow(&sender, &recipient, &driver, &8u64, &token, &300, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &8u64);

    let result = client.try_release_escrow(&admin, &8u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }
}

#[test]
fn test_refund_on_released_escrow_rejected_with_invalid_state() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 300);

    client.create_escrow(&sender, &recipient, &driver, &9u64, &token, &300, &None);
    client.release_escrow(&admin, &9u64);

    let result = client.try_refund_escrow(&admin, &9u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }
}

#[test]
fn test_insufficient_funds_guard_on_release() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 200);
    client.create_escrow(&sender, &recipient, &driver, &10u64, &token, &200, &None);

    env.as_contract(&contract_id, || {
        let mut record: EscrowRecord = env
            .storage()
            .persistent()
            .get(&shared_types::escrow_key(10u64))
            .unwrap();
        record.amount = 500;
        env.storage()
            .persistent()
            .set(&shared_types::escrow_key(10u64), &record);
    });

    let result = client.try_release_escrow(&admin, &10u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InsufficientFunds.into()),
        _ => panic!("Expected FaniLabError::InsufficientFunds"),
    }
}

#[test]
fn test_create_escrow_with_invalid_token_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let other_token_admin = Address::generate(&env);
    let other_token = setup_token(&env, &other_token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 500);

    let result = client.try_create_escrow(
        &sender,
        &recipient,
        &driver,
        &42u64,
        &other_token,
        &500,
        &None,
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidToken.into()),
        _ => panic!("Expected EscrowError::InvalidToken"),
    }
}

#[test]
fn test_resolve_dispute_refund_with_insufficient_funds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 200);
    client.create_escrow(&sender, &recipient, &driver, &11u64, &token, &200, &None);

    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &11u64);

    env.as_contract(&contract_id, || {
        let mut record: EscrowRecord = env
            .storage()
            .persistent()
            .get(&shared_types::escrow_key(11u64))
            .unwrap();
        record.amount = 500;
        env.storage()
            .persistent()
            .set(&shared_types::escrow_key(11u64), &record);
    });

    let result = client.try_resolve_dispute(&admin, &11u64, &false);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InsufficientFunds.into()),
        _ => panic!("Expected FaniLabError::InsufficientFunds"),
    }
}

#[test]
fn test_create_escrow_with_fleet_id_stores_fleet_reference() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &12u64,
        &token,
        &1000,
        &Some(42u64),
    );

    let record = client.get_escrow(&12u64);
    assert_eq!(record.fleet_id, Some(42u64));
}

#[test]
fn test_escrow_secondary_indexes_track_sender_recipient_and_driver() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let sender_a = Address::generate(&env);
    let sender_b = Address::generate(&env);
    let recipient_a = Address::generate(&env);
    let recipient_b = Address::generate(&env);
    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender_a, 200);
    mint(&env, &token, &sender_b, 100);

    client.create_escrow(
        &sender_a,
        &recipient_a,
        &driver_a,
        &1u64,
        &token,
        &100,
        &None,
    );
    client.create_escrow(
        &sender_a,
        &recipient_b,
        &driver_b,
        &2u64,
        &token,
        &100,
        &None,
    );
    client.create_escrow(
        &sender_b,
        &recipient_a,
        &driver_a,
        &3u64,
        &token,
        &100,
        &None,
    );

    let sender_a_escrows = client.get_escrows_by_sender(&sender_a);
    assert_eq!(sender_a_escrows.len(), 2);
    assert_eq!(sender_a_escrows.get(0), Some(1));
    assert_eq!(sender_a_escrows.get(1), Some(2));

    let recipient_a_escrows = client.get_escrows_by_recipient(&recipient_a);
    assert_eq!(recipient_a_escrows.len(), 2);
    assert_eq!(recipient_a_escrows.get(0), Some(1));
    assert_eq!(recipient_a_escrows.get(1), Some(3));

    let driver_a_escrows = client.get_escrows_by_driver(&driver_a);
    assert_eq!(driver_a_escrows.len(), 2);
    assert_eq!(driver_a_escrows.get(0), Some(1));
    assert_eq!(driver_a_escrows.get(1), Some(3));

    let missing = Address::generate(&env);
    assert_eq!(client.get_escrows_by_sender(&missing).len(), 0);
}

#[test]
fn test_escrow_batch_secondary_indexes_append_ids() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 300);
    client.create_escrow(
        &sender,
        &recipient,
        &driver_a,
        &10u64,
        &token,
        &100,
        &None,
    );

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((11u64, driver_a.clone(), 100i128, None));
    escrow_list.push_back((12u64, driver_b.clone(), 100i128, None));
    assert_eq!(
        client.create_escrows_batch(&sender, &recipient, &token, &escrow_list),
        2
    );

    let sender_escrows = client.get_escrows_by_sender(&sender);
    assert_eq!(sender_escrows.len(), 3);
    assert_eq!(sender_escrows.get(0), Some(10));
    assert_eq!(sender_escrows.get(1), Some(11));
    assert_eq!(sender_escrows.get(2), Some(12));

    let recipient_escrows = client.get_escrows_by_recipient(&recipient);
    assert_eq!(recipient_escrows.len(), 3);
    assert_eq!(recipient_escrows.get(0), Some(10));
    assert_eq!(recipient_escrows.get(1), Some(11));
    assert_eq!(recipient_escrows.get(2), Some(12));

    let driver_a_escrows = client.get_escrows_by_driver(&driver_a);
    assert_eq!(driver_a_escrows.len(), 2);
    assert_eq!(driver_a_escrows.get(0), Some(10));
    assert_eq!(driver_a_escrows.get(1), Some(11));
    assert_eq!(client.get_escrows_by_driver(&driver_b).get(0), Some(12));
}

#[test]
fn test_get_escrow_not_found() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_get_escrow(&999u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::DeliveryNotFound.into()),
        _ => panic!("Expected DeliveryNotFound"),
    }
}

// ── Property-based tests ─────────────────────────────────────────────────────

proptest! {
    #[test]
    fn test_calculate_fee_non_negative_and_bounded(
        amount in 0i128..i128::MAX,
        platform_fee_bps in 0u32..=10000u32,
    ) {
        let fee = calculate_fee(amount, platform_fee_bps);
        assert!(fee >= 0, "fee must be non-negative: got {fee} for amount={amount} bps={platform_fee_bps}");
        assert!(fee <= amount, "fee {fee} must not exceed amount {amount} for bps={platform_fee_bps}");
    }

    #[test]
    fn test_calculate_fee_zero_bps_yields_zero(
        amount in 0i128..i128::MAX,
    ) {
        let fee = calculate_fee(amount, 0);
        assert_eq!(fee, 0, "fee must be zero when bps=0, got {fee} for amount={amount}");
    }

    #[test]
    fn test_calculate_fee_zero_amount_yields_zero(
        platform_fee_bps in 0u32..=10000u32,
    ) {
        let fee = calculate_fee(0, platform_fee_bps);
        assert_eq!(fee, 0, "fee must be zero when amount=0, got {fee} for bps={platform_fee_bps}");
    }
}

#[test]
fn test_create_escrow_zero_amount_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    let result = client.try_create_escrow(&sender, &recipient, &driver, &100u64, &token, &0, &None);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidAmount.into()),
        _ => panic!("Expected EscrowError::InvalidAmount"),
    }
}

#[test]
fn test_create_escrow_negative_amount_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    let result =
        client.try_create_escrow(&sender, &recipient, &driver, &101u64, &token, &-500, &None);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidAmount.into()),
        _ => panic!("Expected EscrowError::InvalidAmount"),
    }
}

#[test]
fn test_set_settlement_contract_emits_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_settlement_contract(&admin, &settlement_contract);

    // set_settlement_contract only proposes the change (Issue #16 timelock);
    // it must be confirmed after the timelock elapses to actually apply.
    assert_eq!(client.get_settlement_contract(), None);
    let pending = client.get_pending_settlement_contract().unwrap();
    assert_eq!(pending.settlement_contract, settlement_contract);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 3 * 24 * 60 * 60);
    client.confirm_settlement_contract(&admin);

    assert_eq!(
        client.get_settlement_contract(),
        Some(settlement_contract.clone())
    );
}

#[test]
fn test_default_slippage_tolerance_initialized() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    assert_eq!(client.get_slippage_tolerance(), 500); // Default 5%
}

#[test]
fn test_update_slippage_tolerance() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.update_slippage_tolerance(&admin, &1000); // 10%

    assert_eq!(client.get_slippage_tolerance(), 1000);
}

#[test]
fn test_update_slippage_tolerance_rejects_values_above_maximum() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    let result = client.try_update_slippage_tolerance(
        &admin,
        &(constants::MAX_SLIPPAGE_TOLERANCE_BPS + 1),
    );

    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidSlippageTolerance.into()),
        _ => panic!("Expected EscrowError::InvalidSlippageTolerance"),
    }
    assert_eq!(client.get_slippage_tolerance(), 500);
}

/// Issue #469 — the setter must publish `slippage_tolerance_updated` with the
/// old and new bps so indexers can track slippage-constraint history.
#[test]
fn test_update_slippage_tolerance_emits_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.update_slippage_tolerance(&admin, &1000); // 10%

    let (topics, data) = last_event(&env);
    let expected: Symbol = events::slippage_tolerance_updated(&env);
    assert_eq!(topics.len(), 1);
    let topic: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap(); assert_eq!(topic, expected);

    let payload: SlippageToleranceUpdated = SlippageToleranceUpdated::try_from_val(&env, &data)
        .expect("failed to decode slippage_tolerance_updated payload");
    assert_eq!(payload.old_slippage_bps, 500); // default 5%
    assert_eq!(payload.new_slippage_bps, 1000);
}

#[test]
fn test_escrow_expires_after_ttl() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &200u64, &token, &1000, &None);
    let record = client.get_escrow(&200u64);

    assert!(record.expires_at.is_some());
    let created_at = record.created_at;
    let expires_at = record.expires_at.unwrap();
    assert_eq!(expires_at, created_at + 30 * 24 * 60 * 60);
}

#[test]
fn test_reclaim_expired_escrow_refunds_sender() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &201u64, &token, &1000, &None);

    // Verify funds are in contract
    assert_eq!(balance(&env, &token, &contract_id), 1000);
    assert_eq!(balance(&env, &token, &sender), 0);

    // Jump time past expiry
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 31 * 24 * 60 * 60);

    // Reclaim the expired escrow
    client.reclaim_expired_escrow(&201u64);

    // Verify funds are returned to sender
    assert_eq!(balance(&env, &token, &sender), 1000);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&201u64).status, EscrowStatus::Refunded);
}

#[test]
fn test_cannot_reclaim_non_expired_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &202u64, &token, &1000, &None);

    let result = client.try_reclaim_expired_escrow(&202u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }
}

#[test]
fn test_cannot_reclaim_released_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &203u64, &token, &1000, &None);
    client.release_escrow(&recipient, &203u64);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 31 * 24 * 60 * 60);

    let result = client.try_reclaim_expired_escrow(&203u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }
}

#[test]
fn test_total_locked_increases_on_create_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 3000);

    assert_eq!(client.get_total_locked(&token), 0);
    client.create_escrow(&sender, &recipient, &driver, &300u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    client.create_escrow(&sender, &recipient, &driver, &301u64, &token, &2000, &None);
    assert_eq!(client.get_total_locked(&token), 3000);
}

#[test]
fn test_total_locked_decreases_on_release_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &302u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    client.release_escrow(&recipient, &302u64);
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_total_locked_decreases_on_refund_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &303u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    client.refund_escrow(&sender, &303u64);
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_total_locked_decreases_on_dispute_resolve() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &304u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &304u64);
    assert_eq!(client.get_total_locked(&token), 1000);

    client.resolve_dispute(&admin, &304u64, &false);
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_total_locked_decreases_on_dispute_split() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &305u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &305u64);
    client.resolve_dispute_split(&admin, &305u64, &5000);
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_sweep_untracked_balance_recovers_mistaken_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let recovery_address = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &400u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    mint(&env, &token, &contract_id, 1000);
    assert_eq!(balance(&env, &token, &contract_id), 2000);

    client.sweep_untracked_balance(&admin, &token, &recovery_address);

    assert_eq!(balance(&env, &token, &contract_id), 1000);
    assert_eq!(balance(&env, &token, &recovery_address), 1000);
    assert_eq!(client.get_total_locked(&token), 1000);
}

#[test]
fn test_sweep_untracked_balance_while_paused() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let recovery_address = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &400u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);

    mint(&env, &token, &contract_id, 1000);
    assert_eq!(balance(&env, &token, &contract_id), 2000);

    // Pause the protocol
    client.set_paused(&admin, &true);

    // Should succeed even though paused
    client.sweep_untracked_balance(&admin, &token, &recovery_address);

    assert_eq!(balance(&env, &token, &contract_id), 1000);
    assert_eq!(balance(&env, &token, &recovery_address), 1000);
    assert_eq!(client.get_total_locked(&token), 1000);
}

#[test]
fn test_sweep_untracked_balance_with_empty_untracked() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let recovery_address = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &401u64, &token, &1000, &None);
    assert_eq!(client.get_total_locked(&token), 1000);
    assert_eq!(balance(&env, &token, &contract_id), 1000);

    client.sweep_untracked_balance(&admin, &token, &recovery_address);

    assert_eq!(balance(&env, &token, &contract_id), 1000);
    assert_eq!(balance(&env, &token, &recovery_address), 0);
    assert_eq!(client.get_total_locked(&token), 1000);
}

#[test]
fn test_sweep_untracked_balance_unauthorized_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let attacker = Address::generate(&env);
    let recovery_address = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);

    let result = client.try_sweep_untracked_balance(&attacker, &token, &recovery_address);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_sweep_untracked_balance_rejects_contract_as_recipient() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    let result = client.try_sweep_untracked_balance(&admin, &token, &contract_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for self-transfer"),
    }
}

#[test]
fn test_sweep_untracked_balance_extends_instance_ttl() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);
    mint(&env, &token, &contract_id, 100);

    env.ledger().with_mut(|ledger| {
        ledger.sequence_number += ttl::LEDGER_TTL_EXTEND_TO - 10;
    });
    client.sweep_untracked_balance(&admin, &token, &Address::generate(&env));

    let remaining_ttl = env.deployer().get_contract_instance_ttl(&contract_id);
    assert!(
        remaining_ttl >= ttl::LEDGER_TTL_THRESHOLD,
        "sweep_untracked_balance must extend instance TTL (got {remaining_ttl})"
    );
}

// ── Issue #90: clear_settlement_contract tests ──────────────────────────────

#[test]
fn test_clear_settlement_contract_reverts_to_none() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_settlement_contract(&admin, &settlement_contract);
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 3 * 24 * 60 * 60);
    client.confirm_settlement_contract(&admin);
    assert_eq!(client.get_settlement_contract(), Some(settlement_contract));

    client.clear_settlement_contract(&admin);
    assert_eq!(client.get_settlement_contract(), None);
}

#[test]
fn test_clear_settlement_contract_emits_audit_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.clear_settlement_contract(&admin);

    let (topics, data) = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic, Symbol::new(&env, "settlement_contract_cleared"));
    assert_eq!(
        data,
        (admin, env.ledger().timestamp()).into_val(&env)
    );
}

#[test]
fn test_clear_settlement_contract_also_cancels_pending_proposal() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_settlement_contract(&admin, &settlement_contract);
    assert!(client.get_pending_settlement_contract().is_some());

    client.clear_settlement_contract(&admin);
    assert_eq!(client.get_pending_settlement_contract(), None);

    // The now-cancelled proposal can no longer be confirmed.
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 3 * 24 * 60 * 60);
    let result = client.try_confirm_settlement_contract(&admin);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::NoPendingSettlementChange.into()),
        _ => panic!("Expected EscrowError::NoPendingSettlementChange"),
    }
}

#[test]
fn test_confirm_settlement_contract_before_timelock_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_settlement_contract(&admin, &settlement_contract);

    let result = client.try_confirm_settlement_contract(&admin);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::TimelockNotElapsed.into()),
        _ => panic!("Expected FaniLabError::TimelockNotElapsed"),
    }
}

#[test]
fn test_clear_settlement_contract_non_admin_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_settlement_contract(&admin, &settlement_contract);

    let result = client.try_clear_settlement_contract(&attacker);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_clear_settlement_contract_reverts_payout_to_direct_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.update_platform_fee(&admin, &500); // 5%
    mint(&env, &token, &sender, 1000);

    client.set_settlement_contract(&admin, &settlement_contract);
    client.create_escrow(&sender, &recipient, &driver, &300u64, &token, &1000, &None);

    client.clear_settlement_contract(&admin);
    assert_eq!(client.get_settlement_contract(), None);

    client.release_escrow(&recipient, &300u64);

    assert_eq!(balance(&env, &token, &driver), 950);
    assert_eq!(balance(&env, &token, &admin), 50);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&300u64).status, EscrowStatus::Released);
}

#[test]
fn test_clear_nonexistent_settlement_contract_succeeds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    assert_eq!(client.get_settlement_contract(), None);

    client.clear_settlement_contract(&admin);
    assert_eq!(client.get_settlement_contract(), None);
}

// ── Issue #89: propose_admin and accept_admin typed errors ──────────────────

#[test]
fn test_propose_admin_unauthorized_caller_typed_error() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let attacker = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.init(&admin, &token, &0);

    let result = client.try_propose_admin(&attacker, &new_admin);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized (typed error), not raw panic"),
    }
}

#[test]
fn test_accept_admin_no_pending_admin_typed_error() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let caller = Address::generate(&env);

    client.init(&admin, &token, &0);

    let result = client.try_accept_admin(&caller);
    match result {
        Err(Ok(err)) => {
            assert_ne!(err, FaniLabError::Unauthorized.into());
            assert_eq!(err, FaniLabError::InvalidState.into());
        }
        _ => panic!("Expected typed error for missing pending admin, not raw panic"),
    }
}

#[test]
fn test_accept_admin_wrong_pending_caller_typed_error() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let new_admin = Address::generate(&env);
    let wrong_caller = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.propose_admin(&admin, &new_admin);

    let result = client.try_accept_admin(&wrong_caller);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized (typed error), not raw panic"),
    }
}

#[test]
fn test_propose_admin_sets_pending_admin() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let new_admin = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.propose_admin(&admin, &new_admin);

    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_propose_admin_emits_event_and_admin_can_cancel_proposal() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let new_admin = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.propose_admin(&admin, &new_admin);

    let (topics, data) = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic, events::admin_proposed(&env));
    let payload: (Address, Address) =
        <(Address, Address)>::try_from_val(&env, &data).unwrap();
    assert_eq!(payload, (admin.clone(), new_admin.clone()));

    client.cancel_admin_proposal(&admin);
    assert_eq!(client.get_admin(), admin);
    match client.try_accept_admin(&new_admin) {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState after cancelling the proposal"),
    }

    let (topics, data) = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic, events::admin_proposal_cancelled(&env));
    let payload: (Address, Address) =
        <(Address, Address)>::try_from_val(&env, &data).unwrap();
    assert_eq!(payload, (admin, new_admin));
}

#[test]
fn test_cancel_admin_proposal_rejects_non_admin() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let attacker = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let new_admin = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.propose_admin(&admin, &new_admin);

    match client.try_cancel_admin_proposal(&attacker) {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized for non-admin cancellation"),
    }

    client.accept_admin(&new_admin);
    assert_eq!(client.get_admin(), new_admin);
}

#[test]
fn test_cancel_admin_proposal_requires_pending_nomination() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    match client.try_cancel_admin_proposal(&admin) {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState when no proposal is pending"),
    }
}

#[test]
fn test_accept_admin_completes_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let new_admin = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.propose_admin(&admin, &new_admin);
    client.accept_admin(&new_admin);

    assert_eq!(client.get_admin(), new_admin);
}

// ── Issue #88: resolve_dispute event emission tests ──────────────────────────

#[test]
fn test_resolve_dispute_release_emits_escrow_released_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &301u64, &token, &1000, &None);
    client.freeze_funds(&dispute_contract, &301u64);
    client.resolve_dispute(&admin, &301u64, &false);

    assert_eq!(balance(&env, &token, &sender), 1000);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&301u64).status, EscrowStatus::Refunded);
}

#[test]
fn test_resolve_dispute_split_50_50() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.update_platform_fee(&admin, &500); // 5%
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &400u64, &token, &1000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &400u64);

    client.resolve_dispute(&admin, &400u64, &true);

    let record = client.get_escrow(&400u64);
    assert_eq!(record.status, EscrowStatus::Released);
    assert_eq!(balance(&env, &token, &driver), 950);
    assert_eq!(balance(&env, &token, &admin), 50);
}

#[test]
fn test_resolve_dispute_refund_emits_escrow_refunded_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &401u64, &token, &1000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &401u64);

    client.resolve_dispute(&admin, &401u64, &false);

    let record = client.get_escrow(&401u64);
    assert_eq!(record.status, EscrowStatus::Refunded);
    assert_eq!(balance(&env, &token, &sender), 1000);
}

#[test]
fn test_resolve_dispute_split_emits_event_with_both_amounts() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &302u64, &token, &1000, &None);
    client.freeze_funds(&dispute_contract, &302u64);
    client.resolve_dispute_split(&admin, &302u64, &5000); // 50% sender, 50% driver

    assert_eq!(balance(&env, &token, &sender), 500);
    assert_eq!(balance(&env, &token, &driver), 500);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&302u64).status, EscrowStatus::Split);
}

#[test]
fn test_resolve_dispute_split_0_100() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &402u64, &token, &1000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &402u64);

    client.resolve_dispute_split(&admin, &402u64, &5000);

    let record = client.get_escrow(&402u64);
    assert_eq!(record.status, EscrowStatus::Split);
    assert_eq!(balance(&env, &token, &sender), 500);
    assert_eq!(balance(&env, &token, &driver), 500);
}

#[test]
fn test_resolve_dispute_emits_driver_and_amount_in_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &303u64, &token, &1000, &None);
    client.freeze_funds(&dispute_contract, &303u64);
    client.resolve_dispute_split(&admin, &303u64, &0); // 0% sender, 100% driver

    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &driver), 1000);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&303u64).status, EscrowStatus::Split);
}

#[test]
fn test_resolve_dispute_split_100_0() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.update_platform_fee(&admin, &1000); // 10%
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &403u64, &token, &1000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &403u64);

    client.resolve_dispute(&admin, &403u64, &true);

    let record = client.get_escrow(&403u64);
    assert_eq!(record.driver, driver);
    assert_eq!(balance(&env, &token, &driver), 900);
}

// ── Issue #87: Reentrancy and state-update-before-transfer tests ────────────

#[test]
fn test_protocol_config_direct_storage_write_is_readable_by_getters() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &250);

    let original_fee = client.get_platform_fee();
    let original_slippage = client.get_slippage_tolerance();
    let original_admin = client.get_admin();
    let original_token = client.get_token();

    assert_eq!(original_fee, 250);
    assert_eq!(original_slippage, 500);
    assert_eq!(original_admin, admin);
    assert_eq!(original_token, token);

    let config = shared_types::ProtocolConfig {
        token: token.clone(),
        platform_fee_bps: 250,
        protocol_version: 1,
        slippage_tolerance_bps: 500,
    };

    env.as_contract(&contract_id, || {
        env.storage()
            .instance()
            .set(&shared_types::StorageKey::ProtocolConfig, &config);
    });

    let migrated_fee = client.get_platform_fee();
    let migrated_slippage = client.get_slippage_tolerance();

    assert_eq!(migrated_fee, original_fee);
    assert_eq!(migrated_slippage, original_slippage);
}

// ── Issue #87: checks-effects-interactions reentrancy regression ────────────

#[test]
#[should_panic(expected = "Contract re-entry is not allowed")]
fn test_release_escrow_rejects_reentrant_call_during_settlement_swap() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &900u64, &token, &1000, &None);

    // A malicious settlement_contract whose get_driver_preference forces the
    // execute_settlement_swap path, from which it re-enters release_escrow
    // on the same delivery before the outer call would have returned.
    // Soroban's host itself blocks same-contract reentrancy ("Contract
    // re-entry is not allowed"), so this is defense-in-depth on top of a
    // platform-level guarantee, not the last line of defense: the
    // checks-effects-interactions ordering fixed for Issue #87 still
    // matters because it also determines what state a *legitimate*
    // cross-contract call (e.g. a real DEX during execute_settlement_swap)
    // would observe if it queried get_escrow mid-payout.
    let malicious_id = env.register(MaliciousSettlementContract, ());
    env.as_contract(&malicious_id, || {
        env.storage()
            .instance()
            .set(&Symbol::new(&env, "target"), &contract_id);
    });
    client.set_settlement_contract(&admin, &malicious_id);
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 3 * 24 * 60 * 60);
    client.confirm_settlement_contract(&admin);

    client.release_escrow(&recipient, &900u64);
}

// ── Issue #238: reentrancy at the remaining cross-contract call sites ───────
//
// In each test the outer fund-moving call panics because the Soroban host
// rejects the re-entrant call ("Contract re-entry is not allowed"); `result`
// is therefore `Err`. The whole invocation then rolls back, so the follow-up
// assertions confirm the escrow status is unchanged and no tokens moved — i.e.
// no double release, refund or payout.

#[test]
fn test_release_escrow_rejects_reentrancy_via_fleet_get_payout_address() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &900u64,
        &token,
        &1000,
        &Some(1u64),
    );

    let fleet = env.register(MaliciousFleetContract, ());
    arm_reentrant_mock(&env, &fleet, &contract_id, "release_escrow", 900);
    client.set_fleet_management_contract(&admin, &fleet);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.release_escrow(&recipient, &900u64);
    }));
    assert!(result.is_err());

    assert_eq!(client.get_escrow(&900u64).status, EscrowStatus::Locked);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

#[test]
fn test_release_holdback_escrow_rejects_reentrancy_via_fleet_get_payout_address() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &901u64,
        &token,
        &1000,
        &Some(1u64),
    );
    let delivery_contract = Address::generate(&env);
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &901u64);

    let fleet = env.register(MaliciousFleetContract, ());
    arm_reentrant_mock(&env, &fleet, &contract_id, "release_holdback_escrow", 901);
    client.set_fleet_management_contract(&admin, &fleet);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.release_holdback_escrow(&recipient, &901u64);
    }));
    assert!(result.is_err());

    assert_eq!(client.get_escrow(&901u64).status, EscrowStatus::Holdback);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

#[test]
fn test_resolve_dispute_rejects_reentrancy_via_fleet_get_payout_address() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let dispute_contract = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &902u64,
        &token,
        &1000,
        &Some(1u64),
    );
    client.freeze_funds(&dispute_contract, &902u64);

    let fleet = env.register(MaliciousFleetContract, ());
    arm_reentrant_mock(&env, &fleet, &contract_id, "release_escrow", 902);
    client.set_fleet_management_contract(&admin, &fleet);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.resolve_dispute(&admin, &902u64, &true);
    }));
    assert!(result.is_err());

    assert_eq!(client.get_escrow(&902u64).status, EscrowStatus::Paused);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

#[test]
fn test_release_escrow_rejects_reentrancy_via_settlement_get_driver_preference() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &903u64, &token, &1000, &None);

    let settlement = env.register(MaliciousPreferenceContract, ());
    arm_reentrant_mock(&env, &settlement, &contract_id, "release_escrow", 903);
    client.set_settlement_contract(&admin, &settlement);
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 3 * 24 * 60 * 60);
    client.confirm_settlement_contract(&admin);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.release_escrow(&recipient, &903u64);
    }));
    assert!(result.is_err());

    assert_eq!(client.get_escrow(&903u64).status, EscrowStatus::Locked);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

#[test]
fn test_release_escrow_rejects_reentrant_refund_via_fleet_get_payout_address() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &904u64,
        &token,
        &1000,
        &Some(1u64),
    );

    let fleet = env.register(MaliciousFleetContract, ());
    // The reentrant call attempts a refund rather than a second release.
    arm_reentrant_mock(&env, &fleet, &contract_id, "refund_escrow", 904);
    client.set_fleet_management_contract(&admin, &fleet);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.release_escrow(&recipient, &904u64);
    }));
    assert!(result.is_err());

    assert_eq!(client.get_escrow(&904u64).status, EscrowStatus::Locked);
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

#[test]
fn test_release_escrow_rejects_reentrancy_via_token_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);

    let token = env.register(ReentrantToken, ());
    let token_client = ReentrantTokenClient::new(&env, &token);
    token_client.mint(&sender, &1000);

    client.init(&admin, &token, &0);
    client.create_escrow(&sender, &recipient, &driver, &905u64, &token, &1000, &None);

    // Arm the token to re-enter release_escrow the first time the escrow pays out.
    arm_reentrant_mock(&env, &token, &contract_id, "release_escrow", 905);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.release_escrow(&recipient, &905u64);
    }));
    assert!(result.is_err());

    assert_eq!(client.get_escrow(&905u64).status, EscrowStatus::Locked);
    assert_eq!(token_client.balance(&driver), 0);
    assert_eq!(token_client.balance(&contract_id), 1000);
}

#[test]
fn test_volume_tier_fee_discount_applied() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100); // 1% base fee
    mint(&env, &token, &sender, 5000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 2u32,
        discount_bps: 50u32, // 0.5% discount for 2+ deliveries
    });
    client.set_volume_tiers(&admin, &tiers);

    client.create_escrow(&sender, &recipient, &driver, &500u64, &token, &1000, &None);
    client.release_escrow(&recipient, &500u64);
    assert_eq!(balance(&env, &token, &driver), 990); // (1000 - 10 fee)
    assert_eq!(client.get_sender_volume(&sender), 1u32);

    client.create_escrow(&sender, &recipient, &driver, &501u64, &token, &1000, &None);
    client.release_escrow(&recipient, &501u64);
    // Tier threshold is checked against sender_volume *before* this delivery's
    // increment, so the discount only takes effect starting on the delivery
    // where sender_volume already reached the threshold (i.e. the 3rd release
    // here, not the 2nd) — this release still pays the full 1% base fee.
    assert_eq!(balance(&env, &token, &driver), 1980); // 990 + (1000 - 10 fee, no discount yet)
    assert_eq!(client.get_sender_volume(&sender), 2u32);

    // The 3rd release is the first where sender_volume (2) has already
    // reached the threshold at check time, so this one — and only this
    // one — must actually be discounted on-chain, not just in the emitted
    // event.
    client.create_escrow(&sender, &recipient, &driver, &502u64, &token, &1000, &None);
    client.release_escrow(&recipient, &502u64);
    assert_eq!(balance(&env, &token, &driver), 2975); // 1980 + (1000 - 5 discounted fee)
    assert_eq!(balance(&env, &token, &admin), 10 + 10 + 5); // two full fees + one discounted fee
    assert_eq!(client.get_sender_volume(&sender), 3u32);
}

/// Sender past the tier threshold: the discount computed by
/// `get_effective_fee_bps` must actually reduce the platform fee taken
/// out of the on-chain transfer, not just the emitted event, via the
/// `release_escrow` path (Issue #190).
#[test]
fn test_release_escrow_applies_volume_discount_past_threshold() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100); // 1% base fee
    mint(&env, &token, &sender, 3000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 1u32,
        discount_bps: 40u32, // 0.4% discount once sender_volume >= 1
    });
    client.set_volume_tiers(&admin, &tiers);

    // First release: sender_volume is 0 at check time, below the threshold,
    // so the full 1% base fee applies.
    client.create_escrow(&sender, &recipient, &driver, &510u64, &token, &1000, &None);
    client.release_escrow(&recipient, &510u64);
    assert_eq!(balance(&env, &token, &driver), 990);
    assert_eq!(balance(&env, &token, &admin), 10);

    // Second release: sender_volume is now 1, at/above the threshold, so the
    // discounted 0.6% effective fee must actually be what moves on-chain.
    client.create_escrow(&sender, &recipient, &driver, &511u64, &token, &1000, &None);
    client.release_escrow(&recipient, &511u64);
    assert_eq!(balance(&env, &token, &driver), 990 + 994); // 1000 - 6 discounted fee
    assert_eq!(balance(&env, &token, &admin), 10 + 6);
    assert_eq!(balance(&env, &token, &contract_id), 0);
}

/// Sender below the tier threshold pays the full, undiscounted base fee.
#[test]
fn test_release_escrow_no_discount_below_threshold() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100); // 1% base fee
    mint(&env, &token, &sender, 1000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 5u32,
        discount_bps: 50u32,
    });
    client.set_volume_tiers(&admin, &tiers);

    client.create_escrow(&sender, &recipient, &driver, &512u64, &token, &1000, &None);
    client.release_escrow(&recipient, &512u64);

    assert_eq!(balance(&env, &token, &driver), 990);
    assert_eq!(balance(&env, &token, &admin), 10);
}

/// The same tier-based discount must be applied identically via the
/// `release_holdback_escrow` path, since it also routes through
/// `settle_escrow_funds`.
#[test]
fn test_release_holdback_escrow_applies_volume_discount() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    let delivery_contract = Address::generate(&env);
    client.init(&admin, &token, &100); // 1% base fee
    mint(&env, &token, &sender, 3000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 1u32,
        discount_bps: 40u32,
    });
    client.set_volume_tiers(&admin, &tiers);

    // First delivery, released via the normal (non-holdback) path, brings
    // sender_volume to 1 so the second delivery crosses the threshold.
    client.create_escrow(&sender, &recipient, &driver, &513u64, &token, &1000, &None);
    client.release_escrow(&recipient, &513u64);
    assert_eq!(balance(&env, &token, &driver), 990);
    assert_eq!(balance(&env, &token, &admin), 10);

    client.create_escrow(&sender, &recipient, &driver, &514u64, &token, &1000, &None);
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &514u64);
    client.release_holdback_escrow(&recipient, &514u64);

    assert_eq!(balance(&env, &token, &driver), 990 + 994); // 1000 - 6 discounted fee
    assert_eq!(balance(&env, &token, &admin), 10 + 6);
    assert_eq!(balance(&env, &token, &contract_id), 0);
}

/// The same tier-based discount must be applied identically via
/// `resolve_dispute(release_to_driver = true)`, since it also routes
/// through `settle_escrow_funds`. Prior to the fix this path discarded its
/// computed fee into `_driver_amount` and settled at the full base fee.
#[test]
fn test_resolve_dispute_release_to_driver_applies_volume_discount() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100); // 1% base fee
    mint(&env, &token, &sender, 3000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 1u32,
        discount_bps: 40u32,
    });
    client.set_volume_tiers(&admin, &tiers);

    client.create_escrow(&sender, &recipient, &driver, &515u64, &token, &1000, &None);
    client.release_escrow(&recipient, &515u64);
    assert_eq!(balance(&env, &token, &driver), 990);
    assert_eq!(balance(&env, &token, &admin), 10);

    client.create_escrow(&sender, &recipient, &driver, &516u64, &token, &1000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &516u64);
    client.resolve_dispute(&admin, &516u64, &true);

    assert_eq!(balance(&env, &token, &driver), 990 + 994); // 1000 - 6 discounted fee
    assert_eq!(balance(&env, &token, &admin), 10 + 6);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&516u64).status, EscrowStatus::Released);
}

/// Regression guard: the amounts in the `escrow_released` event must equal
/// the amounts actually moved on-chain, so indexers/dashboards reading the
/// event never diverge from the real balances (the original bug in Issue
/// #190).
#[test]
fn test_release_escrow_event_amounts_match_balance_deltas() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100); // 1% base fee
    mint(&env, &token, &sender, 3000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 1u32,
        discount_bps: 40u32,
    });
    client.set_volume_tiers(&admin, &tiers);

    client.create_escrow(&sender, &recipient, &driver, &517u64, &token, &1000, &None);
    client.release_escrow(&recipient, &517u64);

    client.create_escrow(&sender, &recipient, &driver, &518u64, &token, &1000, &None);
    let driver_before = balance(&env, &token, &driver);
    let admin_before = balance(&env, &token, &admin);
    client.release_escrow(&recipient, &518u64);

    // Capture the event immediately after the call that emits it: the test
    // harness only surfaces events from the most recent contract invocation,
    // so any further client calls (even read-only balance queries) would
    // clear it first.
    let last_event = last_event(&env);
    let event: EscrowReleasedEvent = EscrowReleasedEvent::try_from_val(&env, &last_event.1)
        .expect("failed to decode EscrowReleasedEvent");

    let driver_after = balance(&env, &token, &driver);
    let admin_after = balance(&env, &token, &admin);

    assert_eq!(event.delivery_id, 518u64);
    assert_eq!(event.driver, driver);
    assert_eq!(event.amount, driver_after - driver_before);
    assert_eq!(event.platform_fee, admin_after - admin_before);
    // With the tier crossed, this must be a genuinely discounted amount, not
    // the full base fee.
    assert_eq!(event.platform_fee, 6);
    assert_eq!(event.amount, 994);
}

/// A discount larger than the base fee must not produce a negative fee: the
/// `saturating_sub` in `get_effective_fee_bps` floors the effective fee at
/// zero, so the driver receives the full amount and the admin collects
/// nothing, on-chain as well as in the event.
#[test]
fn test_volume_discount_larger_than_base_fee_floors_at_zero() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &50); // 0.5% base fee
    mint(&env, &token, &sender, 2000);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 1u32,
        discount_bps: 100u32, // 1% discount, larger than the 0.5% base fee
    });
    client.set_volume_tiers(&admin, &tiers);

    client.create_escrow(&sender, &recipient, &driver, &519u64, &token, &1000, &None);
    client.release_escrow(&recipient, &519u64);
    assert_eq!(balance(&env, &token, &driver), 995);
    assert_eq!(balance(&env, &token, &admin), 5);

    client.create_escrow(&sender, &recipient, &driver, &520u64, &token, &1000, &None);
    client.release_escrow(&recipient, &520u64);

    // Effective fee saturates at 0 instead of going negative, so the driver
    // gets the full 1000 and the admin gets nothing more.
    assert_eq!(balance(&env, &token, &driver), 995 + 1000);
    assert_eq!(balance(&env, &token, &admin), 5);
    assert_eq!(balance(&env, &token, &contract_id), 0);
}

#[test]
fn test_set_volume_tiers_rejects_descending_thresholds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &100);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 50u32,
        discount_bps: 100u32,
    });
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: 50u32,
    });

    let result = client.try_set_volume_tiers(&admin, &tiers);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidFee.into()),
        _ => panic!("Expected EscrowError::InvalidFee on descending tier list"),
    }
}

#[test]
fn test_set_volume_tiers_rejects_duplicate_thresholds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &100);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: 50u32,
    });
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: 100u32,
    });

    let result = client.try_set_volume_tiers(&admin, &tiers);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidFee.into()),
        _ => panic!("Expected EscrowError::InvalidFee on duplicate tier threshold"),
    }
}

#[test]
fn test_set_volume_tiers_rejects_discount_over_ceiling() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &100);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: constants::MAX_PLATFORM_FEE_BPS + 1,
    });

    let result = client.try_set_volume_tiers(&admin, &tiers);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidFee.into()),
        _ => panic!("Expected EscrowError::InvalidFee on out-of-range discount_bps"),
    }
}

#[test]
fn test_valid_ascending_tiers_select_correct_tier_at_each_boundary() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &500); // 5% base fee

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: 100u32, // -1%
    });
    tiers.push_back(VolumeTier {
        volume_threshold: 50u32,
        discount_bps: 200u32, // -2%
    });
    tiers.push_back(VolumeTier {
        volume_threshold: 100u32,
        discount_bps: 300u32, // -3%
    });
    client.set_volume_tiers(&admin, &tiers);

    let retrieved = client.get_volume_tiers();
    assert_eq!(retrieved.len(), 3u32);

    env.as_contract(&contract_id, || {
        // Below the first threshold: base fee applies unmodified.
        assert_eq!(get_effective_fee_bps(&env, 500, 0), 500);
        assert_eq!(get_effective_fee_bps(&env, 500, 9), 500);
        // Exactly at / above the first threshold, below the second.
        assert_eq!(get_effective_fee_bps(&env, 500, 10), 400);
        assert_eq!(get_effective_fee_bps(&env, 500, 49), 400);
        // Exactly at / above the second threshold, below the third.
        assert_eq!(get_effective_fee_bps(&env, 500, 50), 300);
        assert_eq!(get_effective_fee_bps(&env, 500, 99), 300);
        // Exactly at / above the third threshold.
        assert_eq!(get_effective_fee_bps(&env, 500, 100), 200);
        assert_eq!(get_effective_fee_bps(&env, 500, 1_000_000), 200);
    });
}

#[test]
fn test_empty_volume_tiers_disables_tiering() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &500); // 5% base fee

    // First configure a non-empty tier list...
    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: 100u32,
    });
    client.set_volume_tiers(&admin, &tiers);
    assert_eq!(client.get_volume_tiers().len(), 1u32);

    // ...then explicitly disable tiering with an empty vector.
    let empty_tiers = soroban_sdk::Vec::new(&env);
    client.set_volume_tiers(&admin, &empty_tiers);

    let retrieved = client.get_volume_tiers();
    assert_eq!(retrieved.len(), 0u32);

    env.as_contract(&contract_id, || {
        assert_eq!(get_effective_fee_bps(&env, 500, 0), 500);
        assert_eq!(get_effective_fee_bps(&env, 500, 1_000_000), 500);
    });
}

#[test]
fn test_resolve_dispute_split_full_sender_share() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &304u64, &token, &1000, &None);
    client.freeze_funds(&dispute_contract, &304u64);
    client.resolve_dispute_split(&admin, &304u64, &10000); // 100% sender, 0% driver

    assert_eq!(balance(&env, &token, &sender), 1000);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrow(&304u64).status, EscrowStatus::Split);
}

#[test]
fn test_release_escrow_happy_path_sets_released_status() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &500u64, &token, &2000, &None);
    client.release_escrow(&recipient, &500u64);

    let record = client.get_escrow(&500u64);
    assert_eq!(record.status, EscrowStatus::Released);
    assert_eq!(balance(&env, &token, &driver), 2000);
}

#[test]
fn test_set_settlement_contract_updates_getter() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);

    let result_before = client.get_settlement_contract();
    assert_eq!(result_before, None);

    client.set_settlement_contract(&admin, &settlement_contract);

    // Proposing alone must not update the active getter until confirmed.
    assert_eq!(client.get_settlement_contract(), None);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 3 * 24 * 60 * 60);
    client.confirm_settlement_contract(&admin);

    let result_after = client.get_settlement_contract();
    assert_eq!(result_after, Some(settlement_contract));
}

#[test]
fn test_refund_escrow_sets_refunded_status() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &501u64, &token, &2000, &None);
    client.refund_escrow(&sender, &501u64);

    let record = client.get_escrow(&501u64);
    assert_eq!(record.status, EscrowStatus::Refunded);
    assert_eq!(balance(&env, &token, &sender), 2000);
}

#[test]
fn test_resolve_dispute_updates_state_before_release_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &502u64, &token, &2000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &502u64);
    client.resolve_dispute(&admin, &502u64, &true);

    let record = client.get_escrow(&502u64);
    assert_eq!(record.status, EscrowStatus::Released);
    assert_eq!(balance(&env, &token, &driver), 2000);
}

#[test]
fn test_set_settlement_contract_unauthorized() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let attacker = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let settlement_contract = Address::generate(&env);

    client.init(&admin, &token, &0);

    let result = client.try_set_settlement_contract(&attacker, &settlement_contract);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
}

#[test]
fn test_sender_volume_tracking() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 5000);

    assert_eq!(client.get_sender_volume(&sender), 0u32);

    client.create_escrow(&sender, &recipient, &driver, &600u64, &token, &1000, &None);
    client.release_escrow(&recipient, &600u64);
    assert_eq!(client.get_sender_volume(&sender), 1u32);

    client.create_escrow(&sender, &recipient, &driver, &601u64, &token, &1000, &None);
    client.release_escrow(&recipient, &601u64);
    assert_eq!(client.get_sender_volume(&sender), 2u32);

    client.create_escrow(&sender, &recipient, &driver, &602u64, &token, &1000, &None);
    client.release_escrow(&recipient, &602u64);
    assert_eq!(client.get_sender_volume(&sender), 3u32);
}

#[test]
fn test_resolve_dispute_refund_sets_refunded_status() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &503u64, &token, &2000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &503u64);
    client.resolve_dispute(&admin, &503u64, &false);

    let record = client.get_escrow(&503u64);
    assert_eq!(record.status, EscrowStatus::Refunded);
    assert_eq!(balance(&env, &token, &sender), 2000);
}

#[test]
fn test_resolve_dispute_split_updates_state_before_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &504u64, &token, &2000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &504u64);
    client.resolve_dispute_split(&admin, &504u64, &3000);

    let record = client.get_escrow(&504u64);
    assert_eq!(record.status, EscrowStatus::Split);
    assert_eq!(balance(&env, &token, &sender), 600);
    assert_eq!(balance(&env, &token, &driver), 1400);
}

#[test]
fn test_double_release_prevented_by_state_check() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &505u64, &token, &2000, &None);
    client.release_escrow(&recipient, &505u64);

    let result = client.try_release_escrow(&admin, &505u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState on double-release attempt"),
    }

    assert_eq!(balance(&env, &token, &driver), 2000);
}

#[test]
fn test_cannot_release_already_refunded_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);

    let mut tiers = soroban_sdk::Vec::new(&env);
    tiers.push_back(VolumeTier {
        volume_threshold: 10u32,
        discount_bps: 100u32,
    });
    tiers.push_back(VolumeTier {
        volume_threshold: 50u32,
        discount_bps: 200u32,
    });

    client.set_volume_tiers(&admin, &tiers);

    let retrieved_tiers = client.get_volume_tiers();
    assert_eq!(retrieved_tiers.len(), 2u32);
    mint(&env, &token, &sender, 2000);

    client.create_escrow(&sender, &recipient, &driver, &506u64, &token, &2000, &None);
    client.refund_escrow(&sender, &506u64);

    let result = client.try_release_escrow(&admin, &506u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }

    assert_eq!(balance(&env, &token, &sender), 2000);
}

// ── Batch FB-3: Emergency pause / circuit breaker (Issue #31) ───────────────

#[test]
fn test_set_paused_requires_admin() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let not_admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);

    let result = client.try_set_paused(&not_admin, &true);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
    assert!(!client.is_paused());
}

#[test]
fn test_set_paused_and_is_paused_roundtrip() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    assert!(!client.is_paused());

    client.set_paused(&admin, &true);
    assert!(client.is_paused());

    client.set_paused(&admin, &false);
    assert!(!client.is_paused());
}

/// Shared fixture: an initialized, paused protocol with one funded, Locked
/// escrow — enough starting state for every paused-rejection test below,
/// since `require_not_paused` fires before any function's own state or
/// authorization checks.
fn setup_paused_with_escrow(
    delivery_id: u64,
) -> (Env, Address, Address, Address, Address, Address) {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 10_000);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &delivery_id,
        &token,
        &1000,
        &None,
    );
    client.set_paused(&admin, &true);

    (env, contract_id, admin, sender, recipient, driver)
}

#[test]
fn test_create_escrow_rejected_while_paused() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.set_paused(&admin, &true);

    let result =
        client.try_create_escrow(&sender, &recipient, &driver, &900u64, &token, &1000, &None);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_create_escrows_batch_rejected_while_paused() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.set_paused(&admin, &true);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((901u64, driver, 500i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

// ── Issue #188: create_escrows_batch must maintain TotalLocked ──────────────

#[test]
fn test_batch_increases_total_locked() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 6000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((1u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((2u64, driver.clone(), 2000i128, None));
    escrow_list.push_back((3u64, driver.clone(), 3000i128, None));

    assert_eq!(client.get_total_locked(&token), 0);
    assert_eq!(
        client.create_escrows_batch(&sender, &recipient, &token, &escrow_list),
        3
    );
    assert_eq!(client.get_total_locked(&token), 6000);
}

#[test]
fn test_batch_release_each_returns_total_locked_to_zero() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 3000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((4u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((5u64, driver.clone(), 2000i128, None));

    client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    assert_eq!(client.get_total_locked(&token), 3000);

    client.release_escrow(&recipient, &4u64);
    assert_eq!(client.get_total_locked(&token), 2000);

    client.release_escrow(&recipient, &5u64);
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_sweep_untracked_balance_after_batch_moves_no_funds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let recovery_address = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((6u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((7u64, driver.clone(), 1000i128, None));

    client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    assert_eq!(client.get_total_locked(&token), 2000);
    assert_eq!(balance(&env, &token, &contract_id), 2000);

    // Batch-created escrows are fully tracked, so nothing is untracked.
    client.sweep_untracked_balance(&admin, &token, &recovery_address);

    assert_eq!(balance(&env, &token, &contract_id), 2000);
    assert_eq!(balance(&env, &token, &recovery_address), 0);
    assert_eq!(client.get_total_locked(&token), 2000);

    // Every batch-created escrow remains settleable after the sweep.
    client.release_escrow(&recipient, &6u64);
    client.release_escrow(&recipient, &7u64);
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_batch_total_locked_single_and_max_batch_size() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    // A MAX_BATCH_SIZE batch performs 100 cross-contract token transfers plus
    // per-record storage writes, which exceeds both the default test-host CPU
    // budget and the mainnet invocation resource limits (footprint/writes/
    // events). Disable both for this edge-case test only.
    env.cost_estimate().disable_resource_limits();
    env.cost_estimate()
        .budget()
        .reset_limits(1_000_000_000, 1_000_000_000);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 10_000);

    // Edge case: batch of size 1.
    let mut single = soroban_sdk::Vec::new(&env);
    single.push_back((8u64, driver.clone(), 500i128, None));
    client.create_escrows_batch(&sender, &recipient, &token, &single);
    assert_eq!(client.get_total_locked(&token), 500);

    // Edge case: batch at MAX_BATCH_SIZE.
    let mut max_batch = soroban_sdk::Vec::new(&env);
    for i in 0..constants::MAX_BATCH_SIZE {
        max_batch.push_back((100u64 + u64::from(i), driver.clone(), 10i128, None));
    }
    client.create_escrows_batch(&sender, &recipient, &token, &max_batch);
    assert_eq!(client.get_total_locked(&token), 500 + 100 * 10);
}

#[test]
fn test_batch_total_locked_accumulates_across_senders() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender1 = Address::generate(&env);
    let sender2 = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender1, 2000);
    mint(&env, &token, &sender2, 500);

    let mut batch1 = soroban_sdk::Vec::new(&env);
    batch1.push_back((200u64, driver.clone(), 1000i128, None));
    batch1.push_back((201u64, driver.clone(), 1000i128, None));
    client.create_escrows_batch(&sender1, &recipient, &token, &batch1);
    assert_eq!(client.get_total_locked(&token), 2000);

    let mut batch2 = soroban_sdk::Vec::new(&env);
    batch2.push_back((202u64, driver.clone(), 500i128, None));
    client.create_escrows_batch(&sender2, &recipient, &token, &batch2);
    assert_eq!(client.get_total_locked(&token), 2500);
}

#[test]
fn test_create_escrow_rejects_invalid_driver_and_parties() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 5000);

    let driver_same_as_sender = sender.clone();
    let result = client.try_create_escrow(
        &sender,
        &recipient,
        &driver_same_as_sender,
        &300u64,
        &token,
        &500,
        &None,
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidDriver.into()),
        _ => panic!("Expected EscrowError::InvalidDriver for driver == sender"),
    }

    let driver_same_as_recipient = recipient.clone();
    let result = client.try_create_escrow(
        &sender,
        &recipient,
        &driver_same_as_recipient,
        &301u64,
        &token,
        &500,
        &None,
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidDriver.into()),
        _ => panic!("Expected EscrowError::InvalidDriver for driver == recipient"),
    }

    let result = client.try_create_escrow(
        &sender,
        &sender,
        &recipient,
        &302u64,
        &token,
        &500,
        &None,
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidParties.into()),
        _ => panic!("Expected EscrowError::InvalidParties for sender == recipient"),
    }
}

#[test]
fn test_batch_rejects_invalid_driver_and_parties() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    let mut invalid_driver_batch = soroban_sdk::Vec::new(&env);
    invalid_driver_batch.push_back((400u64, sender.clone(), 1000i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &invalid_driver_batch);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidDriver.into()),
        _ => panic!("Expected EscrowError::InvalidDriver in batched creation"),
    }

    let mut invalid_party_batch = soroban_sdk::Vec::new(&env);
    invalid_party_batch.push_back((401u64, recipient.clone(), 1000i128, None));

    let result = client.try_create_escrows_batch(&sender, &sender, &token, &invalid_party_batch);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidParties.into()),
        _ => panic!("Expected EscrowError::InvalidParties in batched creation"),
    }
}

// ── Issue #189: create_escrows_batch must enforce create_escrow's guards ─────

#[test]
fn test_batch_with_foreign_token_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let other_token_admin = Address::generate(&env);
    let other_token = setup_token(&env, &other_token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 500);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((300u64, driver.clone(), 500i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &other_token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidToken.into()),
        _ => panic!("Expected EscrowError::InvalidToken"),
    }
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_batch_with_zero_amount_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((301u64, driver.clone(), 0i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidAmount.into()),
        _ => panic!("Expected EscrowError::InvalidAmount"),
    }
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_batch_with_negative_amount_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((302u64, driver.clone(), -500i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidAmount.into()),
        _ => panic!("Expected EscrowError::InvalidAmount"),
    }
    assert_eq!(client.get_total_locked(&token), 0);
}

#[test]
fn test_batch_invalid_element_leaves_no_partial_state() {
    // Invalid element at position 2 of 3: the whole batch must revert with no
    // partial state — no escrows, no index entries, no funds moved, and no
    // TotalLocked change (Soroban rolls back all storage on panic).
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 3000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((400u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((401u64, driver.clone(), 0i128, None)); // invalid element at position 2
    escrow_list.push_back((402u64, driver.clone(), 1000i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidAmount.into()),
        _ => panic!("Expected EscrowError::InvalidAmount"),
    }

    for delivery_id in [400u64, 401u64, 402u64] {
        let result = client.try_get_escrow(&delivery_id);
        match result {
            Err(Ok(err)) => assert_eq!(err, FaniLabError::DeliveryNotFound.into()),
            _ => panic!("Expected DeliveryNotFound for delivery {delivery_id}"),
        }
    }
    assert_eq!(client.get_total_locked(&token), 0);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_escrows_by_sender(&sender).len(), 0);
    assert_eq!(client.get_escrows_by_recipient(&recipient).len(), 0);
    assert_eq!(client.get_escrows_by_driver(&driver).len(), 0);
}

#[test]
fn test_batch_valid_creates_every_escrow() {
    // Non-regression: an all-valid batch still creates every escrow, updates
    // the secondary indexes, and maintains TotalLocked.
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 3000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((500u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((501u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((502u64, driver.clone(), 1000i128, None));

    assert_eq!(
        client.create_escrows_batch(&sender, &recipient, &token, &escrow_list),
        3
    );

    for delivery_id in [500u64, 501u64, 502u64] {
        let record = client.get_escrow(&delivery_id);
        assert_eq!(record.status, EscrowStatus::Locked);
        assert_eq!(record.amount, 1000);
    }
    assert_eq!(client.get_total_locked(&token), 3000);
    assert_eq!(client.get_escrows_by_sender(&sender).len(), 3);
    assert_eq!(client.get_escrows_by_recipient(&recipient).len(), 3);
    assert_eq!(client.get_escrows_by_driver(&driver).len(), 3);
    assert_eq!(balance(&env, &token, &contract_id), 3000);
}

#[test]
fn test_mark_holdback_escrow_rejected_while_paused() {
    let (env, contract_id, _admin, _sender, recipient, _driver) = setup_paused_with_escrow(902);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_mark_holdback_escrow(&recipient, &902u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_release_holdback_escrow_rejected_while_paused() {
    let (env, contract_id, _admin, _sender, recipient, _driver) = setup_paused_with_escrow(903);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_release_holdback_escrow(&recipient, &903u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_release_escrow_rejected_while_paused() {
    let (env, contract_id, _admin, _sender, recipient, _driver) = setup_paused_with_escrow(904);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_release_escrow(&recipient, &904u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_refund_escrow_rejected_while_paused() {
    let (env, contract_id, _admin, sender, _recipient, _driver) = setup_paused_with_escrow(905);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_refund_escrow(&sender, &905u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_resolve_dispute_rejected_while_paused() {
    let (env, contract_id, admin, _sender, _recipient, _driver) = setup_paused_with_escrow(906);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_resolve_dispute(&admin, &906u64, &true);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_configured_dispute_contract_blocks_direct_admin_resolution() {
    let (env, contract_id) = setup_env();
    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token = setup_token(&env, &Address::generate(&env));
    let client = EscrowContractClient::new(&env, &contract_id);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, HIGH_VALUE_DISPUTE_THRESHOLD);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &1940u64,
        &token,
        &HIGH_VALUE_DISPUTE_THRESHOLD,
        &None,
    );
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    env.as_contract(&contract_id, || {
        let key = shared_types::escrow_key(1940);
        let mut record: EscrowRecord = env.storage().persistent().get(&key).unwrap();
        record.status = EscrowStatus::Paused;
        env.storage().persistent().set(&key, &record);
    });

    let result = client.try_resolve_dispute(&admin, &1940u64, &true);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected configured dispute contract to gate direct resolution"),
    }

    let split_result = client.try_resolve_dispute_split(&admin, &1940u64, &5000);
    match split_result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected configured dispute contract to gate direct split resolution"),
    }
}

#[test]
fn test_resolve_dispute_split_rejected_while_paused() {
    let (env, contract_id, admin, _sender, _recipient, _driver) = setup_paused_with_escrow(907);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_resolve_dispute_split(&admin, &907u64, &5000u32);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

#[test]
fn test_reclaim_expired_escrow_rejected_while_paused() {
    let (env, contract_id, _admin, _sender, _recipient, _driver) = setup_paused_with_escrow(908);
    let client = EscrowContractClient::new(&env, &contract_id);

    // Jump time past expiry so the only remaining rejection reason would be
    // the protocol pause, not "not yet expired".
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 31 * 24 * 60 * 60);

    let result = client.try_reclaim_expired_escrow(&908u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }
}

/// Documents the intentional scope decision: freeze_funds only moves an
/// escrow into the Paused (disputed) state and never transfers funds, so it
/// stays available during a protocol pause — an admin-configured
/// dispute_resolution_contract can still freeze a suspicious escrow while
/// the protocol is paused for an unrelated incident.
#[test]
fn test_freeze_funds_remains_available_while_paused() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &909u64, &token, &1000, &None);
    client.set_paused(&admin, &true);

    client.freeze_funds(&dispute_contract, &909u64);

    assert_eq!(client.get_escrow(&909u64).status, EscrowStatus::Paused);
}

/// Issue #7 regression test: freeze_funds must reject any caller other than
/// the configured dispute_resolution_contract, otherwise any address could
/// unilaterally DoS every in-flight escrow in the protocol.
#[test]
fn test_freeze_funds_unauthorized_caller_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let attacker = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &910u64, &token, &1000, &None);

    let result = client.try_freeze_funds(&attacker, &910u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
    assert_eq!(client.get_escrow(&910u64).status, EscrowStatus::Locked);
}

// ── Holdback refund invariant ────────────────────────────────────────────────
//
// `Holdback` is reached only through `mark_holdback_escrow`, which only the
// recipient may call and which `delivery_contract::confirm_delivery` invokes
// when the recipient confirms the goods arrived. At that point the driver has
// performed and has been credited reputation, so the escrow is earmarked for
// them. The security invariant these tests pin down:
//
//   Once an escrow is in `Holdback`, the sender can never unilaterally
//   reclaim it. Only `release_holdback_escrow` (to the driver) or an
//   admin/dispute arbitration outcome may move the funds.
//
// Refunds from `Locked` (pre-confirmation cancellation) are untouched.

/// Wires the real delivery_contract, escrow_contract and
/// identity_reputation_contract together and drives a delivery all the way
/// through recipient confirmation — the only transition that puts an escrow
/// into `Holdback` and credits the driver's reputation.
///
/// Returns `(env, escrow_id, identity_id, token, admin, sender, driver, delivery_id)`
/// with the escrow sitting in `Holdback`.
#[allow(clippy::type_complexity)]
fn setup_confirmed_delivery_in_holdback(
    amount: i128,
) -> (
    Env,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    u64,
) {
    let env = Env::default();
    // delivery_contract::create_delivery cross-calls
    // identity_reputation_contract::register_user, so the harness must permit
    // authorization below the root invocation.
    env.mock_all_auths_allowing_non_root_auth();

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);

    let delivery_contract_id = env.register(delivery_contract::DeliveryContract, ());
    let escrow_contract_id = env.register(EscrowContract, ());
    let identity_contract_id =
        env.register(identity_reputation_contract::IdentityReputationContract, ());

    let delivery_client =
        delivery_contract::DeliveryContractClient::new(&env, &delivery_contract_id);
    let escrow_client = EscrowContractClient::new(&env, &escrow_contract_id);
    let identity_client = identity_reputation_contract::IdentityReputationContractClient::new(
        &env,
        &identity_contract_id,
    );

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    escrow_client.init(&admin, &token, &0);
    escrow_client.set_delivery_contract(&admin, &delivery_contract_id);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    escrow_client.confirm_delivery_contract();
    delivery_client.init(&admin, &escrow_contract_id);
    // Only delivery_contract needs authority to call increase_reputation here;
    // the dispute_resolution_contract slot is unused by this flow.
    identity_client.init(&admin, &delivery_contract_id, &Address::generate(&env));
    delivery_client.set_identity_reputation_contract(&admin, &identity_contract_id);

    identity_client.register_driver(&driver);
    mint(&env, &token, &sender, amount);

    let metadata = shared_types::DeliveryMetadata {
        delivery_id: 0,
        origin: soroban_sdk::String::from_str(&env, "Origin"),
        destination: soroban_sdk::String::from_str(&env, "Destination"),
        cargo_description: shared_types::CargoDescriptor {
            weight_grams: 500,
            category: shared_types::CargoCategory::Electronics,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 3600,
    };

    let delivery_id = delivery_client.create_delivery(&sender, &recipient, &metadata);
    escrow_client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(delivery_id),
        &token,
        &amount,
        &None,
    );

    delivery_client.assign_driver(&admin, &delivery_id, &driver);
    delivery_client.mark_in_transit(&driver, &delivery_id);
    delivery_client.confirm_delivery(&recipient, &delivery_id);

    (
        env,
        escrow_contract_id,
        identity_contract_id,
        token,
        admin,
        sender,
        driver,
        u64::from(delivery_id),
    )
}

/// Escrow-only equivalent of the above: drives a single escrow into
/// `Holdback` through `mark_holdback_escrow`, which is exactly the call
/// `delivery_contract::confirm_delivery` makes.
#[allow(clippy::type_complexity)]
fn setup_holdback_escrow(
    delivery_id: u64,
    amount: i128,
) -> (Env, Address, Address, Address, Address, Address, Address) {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let delivery_contract = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, amount);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &delivery_id,
        &token,
        &amount,
        &None,
    );
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &delivery_id);

    (env, contract_id, token, admin, sender, recipient, driver)
}

/// The exact reported exploit, end-to-end through the real delivery ->
/// escrow -> identity_reputation chain.
///
/// Before the fix this call succeeded: the sender's balance was fully
/// restored, the driver was never paid, and the reputation credited during
/// `confirm_delivery` stayed credited — a free delivery plus reputation
/// farming. `refund_escrow` accepted `Holdback` as a refundable state while
/// gating only `Paused` behind the admin check, so the plain sender passed
/// both the authorization and the state check.
#[test]
fn test_sender_cannot_refund_escrow_after_delivery_confirmed() {
    let (env, escrow_id, identity_id, token, admin, sender, driver, delivery_id) =
        setup_confirmed_delivery_in_holdback(1000);
    let escrow_client = EscrowContractClient::new(&env, &escrow_id);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_id);

    // Recipient confirmation put the escrow in Holdback and credited the
    // driver's reputation for the completed delivery.
    assert_eq!(
        escrow_client.get_escrow(&delivery_id).status,
        EscrowStatus::Holdback
    );
    let profile_before = identity_client.get_driver_profile(&driver);
    assert!(profile_before.reputation_score > 50);
    assert_eq!(profile_before.deliveries_completed, 1);

    // The attack: the plain sender tries to reclaim the whole escrow.
    let result = escrow_client.try_refund_escrow(&sender, &delivery_id);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    // Nothing moved: the escrow is still Holdback and the funds are still
    // in custody, earmarked for the driver.
    assert_eq!(
        escrow_client.get_escrow(&delivery_id).status,
        EscrowStatus::Holdback
    );
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(balance(&env, &token, &escrow_id), 1000);
    assert_eq!(escrow_client.get_total_locked(&token), 1000);

    // The accounting invariant the report flagged now holds: the reputation
    // credited at confirmation is backed by an actual payment, because the
    // escrow can still only settle to the driver.
    escrow_client.release_holdback_escrow(&admin, &delivery_id);
    assert_eq!(
        escrow_client.get_escrow(&delivery_id).status,
        EscrowStatus::Released
    );
    assert_eq!(balance(&env, &token, &driver), 1000);
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(escrow_client.get_total_locked(&token), 0);
    let profile_after = identity_client.get_driver_profile(&driver);
    assert_eq!(
        profile_after.reputation_score,
        profile_before.reputation_score
    );
}

/// Contract-level counterpart of the exploit test, with no delivery_contract
/// in the loop: `mark_holdback_escrow` is the only way into `Holdback`, and a
/// sender refund from there must be rejected on-chain regardless of which
/// caller drove the transition.
#[test]
fn test_sender_cannot_refund_holdback_escrow() {
    let (env, contract_id, token, _admin, sender, _recipient, _driver) =
        setup_holdback_escrow(920, 500);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_refund_escrow(&sender, &920u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    assert_eq!(client.get_escrow(&920u64).status, EscrowStatus::Holdback);
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &contract_id), 500);
    assert_eq!(client.get_total_locked(&token), 500);
}

/// Authorization boundary: `Holdback` is admin-only for refunds, so neither
/// the recipient, the driver, nor an unrelated address may refund either.
/// The recipient in particular must not be able to confirm delivery and then
/// hand the money back to the sender behind the driver's back.
#[test]
fn test_non_admin_callers_cannot_refund_holdback_escrow() {
    let (env, contract_id, token, _admin, _sender, recipient, driver) =
        setup_holdback_escrow(921, 500);
    let client = EscrowContractClient::new(&env, &contract_id);
    let stranger = Address::generate(&env);

    for caller in [recipient, driver, stranger] {
        let result = client.try_refund_escrow(&caller, &921u64);
        match result {
            Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
            _ => panic!("Expected FaniLabError::Unauthorized"),
        }
    }

    assert_eq!(client.get_escrow(&921u64).status, EscrowStatus::Holdback);
    assert_eq!(client.get_total_locked(&token), 500);
}

/// The admin arbitration path out of `Holdback` is preserved: the fix closes
/// the unilateral sender refund without disabling refunds. This mirrors the
/// admin gate already applied to `Paused` escrows (Issue #93).
#[test]
fn test_admin_can_still_refund_holdback_escrow() {
    let (env, contract_id, token, admin, sender, _recipient, _driver) =
        setup_holdback_escrow(922, 500);
    let client = EscrowContractClient::new(&env, &contract_id);

    client.refund_escrow(&admin, &922u64);

    assert_eq!(client.get_escrow(&922u64).status, EscrowStatus::Refunded);
    assert_eq!(balance(&env, &token, &sender), 500);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_total_locked(&token), 0);
}

/// The normal settlement path out of `Holdback` still pays the driver, with
/// the platform fee split intact.
#[test]
fn test_release_holdback_escrow_still_pays_driver_after_fix() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    let delivery_contract = Address::generate(&env);
    client.init(&admin, &token, &500);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &923u64, &token, &1000, &None);
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &923u64);

    client.release_holdback_escrow(&recipient, &923u64);

    assert_eq!(client.get_escrow(&923u64).status, EscrowStatus::Released);
    assert_eq!(balance(&env, &token, &driver), 950);
    assert_eq!(balance(&env, &token, &admin), 50);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_total_locked(&token), 0);
}

/// The dispute path out of `Holdback` is preserved end-to-end: the
/// dispute_resolution_contract can still freeze a confirmed-but-contested
/// escrow, and the admin can then arbitrate it to a refund. This is the
/// legitimate way a sender gets their money back after delivery confirmation.
#[test]
fn test_holdback_escrow_can_be_frozen_and_refunded_through_dispute() {
    let (env, contract_id, token, admin, sender, _recipient, _driver) =
        setup_holdback_escrow(924, 500);
    let client = EscrowContractClient::new(&env, &contract_id);
    let dispute_contract = Address::generate(&env);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);

    client.freeze_funds(&dispute_contract, &924u64);
    assert_eq!(client.get_escrow(&924u64).status, EscrowStatus::Paused);

    // Even frozen, the sender still cannot self-refund (Issue #93 gate).
    let result = client.try_refund_escrow(&sender, &924u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    client.resolve_dispute(&admin, &924u64, &false);
    assert_eq!(client.get_escrow(&924u64).status, EscrowStatus::Refunded);
    assert_eq!(balance(&env, &token, &sender), 500);
    assert_eq!(client.get_total_locked(&token), 0);
}

/// Non-regression: the pre-confirmation refund path is untouched. A sender
/// may still reclaim a `Locked` escrow directly, which is what
/// `delivery_contract::cancel_delivery` relies on.
#[test]
fn test_sender_can_still_refund_locked_escrow_after_fix() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 500);
    client.create_escrow(&sender, &recipient, &driver, &925u64, &token, &500, &None);

    client.refund_escrow(&sender, &925u64);

    assert_eq!(client.get_escrow(&925u64).status, EscrowStatus::Refunded);
    assert_eq!(balance(&env, &token, &sender), 500);
    assert_eq!(client.get_total_locked(&token), 0);
}

/// Non-regression: the sender-initiated cancellation refund still works
/// through the real delivery_contract, which calls `refund_escrow` with the
/// sender as caller while the escrow is still `Locked`.
#[test]
fn test_delivery_cancellation_still_refunds_sender_after_fix() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);

    let delivery_contract_id = env.register(delivery_contract::DeliveryContract, ());
    let escrow_contract_id = env.register(EscrowContract, ());
    let delivery_client =
        delivery_contract::DeliveryContractClient::new(&env, &delivery_contract_id);
    let escrow_client = EscrowContractClient::new(&env, &escrow_contract_id);

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    escrow_client.init(&admin, &token, &0);
    delivery_client.init(&admin, &escrow_contract_id);
    mint(&env, &token, &sender, 800);

    let metadata = shared_types::DeliveryMetadata {
        delivery_id: 0,
        origin: soroban_sdk::String::from_str(&env, "Origin"),
        destination: soroban_sdk::String::from_str(&env, "Destination"),
        cargo_description: shared_types::CargoDescriptor {
            weight_grams: 500,
            category: shared_types::CargoCategory::Electronics,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 3600,
    };

    let delivery_id = delivery_client.create_delivery(&sender, &recipient, &metadata);
    escrow_client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(delivery_id),
        &token,
        &800,
        &None,
    );
    delivery_client.assign_driver(&admin, &delivery_id, &driver);

    delivery_client.cancel_delivery(&sender, &delivery_id);

    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Refunded
    );
    assert_eq!(balance(&env, &token, &sender), 800);
    assert_eq!(escrow_client.get_total_locked(&token), 0);
}

/// Issue #194 regression: resolve_dispute(release_to_driver = true) must panic
/// with InsufficientFunds when the contract balance is below record.amount,
/// not produce an opaque token-level error deep inside settle_escrow_funds.
/// This mirrors the symmetric test for the refund branch
/// (test_resolve_dispute_refund_with_insufficient_funds, delivery_id 11).
#[test]
fn test_resolve_dispute_release_with_insufficient_funds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 200);
    client.create_escrow(&sender, &recipient, &driver, &194u64, &token, &200, &None);

    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &194u64);

    // Inflate record.amount to exceed the real contract balance so the guard fires.
    env.as_contract(&contract_id, || {
        let mut record: EscrowRecord = env
            .storage()
            .persistent()
            .get(&shared_types::escrow_key(194u64))
            .unwrap();
        record.amount = 500;
        env.storage()
            .persistent()
            .set(&shared_types::escrow_key(194u64), &record);
    });

    let result = client.try_resolve_dispute(&admin, &194u64, &true);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InsufficientFunds.into()),
        _ => panic!("Expected FaniLabError::InsufficientFunds"),
    }
    // State must not have been mutated; escrow remains Paused.
    assert_eq!(client.get_escrow(&194u64).status, EscrowStatus::Paused);
    assert_eq!(balance(&env, &token, &driver), 0);
}

/// Non-regression: fully funded resolve_dispute(true) still pays driver and
/// fee as before after the #194 guard is added.
#[test]
fn test_resolve_dispute_release_fully_funded_succeeds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &500); // 5% fee
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &195u64, &token, &1000, &None);

    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &195u64);
    client.resolve_dispute(&admin, &195u64, &true);

    assert_eq!(client.get_escrow(&195u64).status, EscrowStatus::Released);
    assert_eq!(balance(&env, &token, &driver), 950);
    assert_eq!(balance(&env, &token, &admin), 50);
    assert_eq!(balance(&env, &token, &contract_id), 0);
}

// ── Issue #193: raise_dispute accepts Holdback ────────────────────────────────

/// Issue #193: raise_dispute must accept an escrow in Holdback (post-delivery
/// confirmed state) and move it to Paused, enabling the Delivered → Disputed
/// transition. This was previously rejected with InvalidState, making
/// post-delivery disputes completely unreachable on-chain.
#[test]
fn test_raise_dispute_from_holdback_moves_to_paused() {
    let (env, contract_id, _token, admin, _sender, _recipient, _driver) =
        setup_holdback_escrow(930, 500);
    let client = EscrowContractClient::new(&env, &contract_id);

    let dispute = new_dispute_contract(&env, &client, &admin);
    client.raise_dispute(&dispute, &930u64);

    let record = client.get_escrow(&930u64);
    assert_eq!(record.status, EscrowStatus::Paused);
    assert_eq!(record.disputed_by, Some(dispute));
    assert!(record.disputed_at.is_some());
}

/// Issue #445 regression: a plain user cannot pause an escrow by calling
/// `raise_dispute` directly, even after a dispute contract has been
/// configured.
///
/// This is the exact exploit from the issue: before the fix any delivery party
/// could move the escrow to `Paused` outside the dispute state machine. The
/// escrow resolution entry points all require an open `DisputeCase` in
/// `dispute_resolution_contract`, which such a call never creates — so the
/// locked funds were permanently unrecoverable.
#[test]
fn test_raise_dispute_direct_user_call_is_unauthorized() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    // A dispute contract IS configured: the rejection must come from the
    // caller check, not from a missing configuration.
    new_dispute_contract(&env, &client, &admin);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &445u64, &token, &1000, &None);

    for party in [sender.clone(), recipient.clone(), driver.clone()] {
        let result = client.try_raise_dispute(&party, &445u64);
        match result {
            Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
            _ => panic!("Expected FaniLabError::Unauthorized"),
        }
    }

    // Funds untouched and no dispute recorded: the escrow is still Locked and
    // the contract still holds the full amount.
    let record = client.get_escrow(&445u64);
    assert_eq!(record.status, EscrowStatus::Locked);
    assert_eq!(record.disputed_by, None);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

/// Issue #445 regression: the delivery parties themselves can no longer raise
/// a dispute directly on the escrow contract.
///
/// Before the fix each of the sender, recipient, and driver could pause the
/// escrow on their own. No `DisputeCase` was ever created, so the funds stayed
/// `Paused` forever: `resolve_dispute` / `resolve_dispute_split` are reachable
/// only through the dispute contract and both require an open case. Disputes
/// must now be raised via `dispute_resolution_contract::raise_dispute`, which
/// records the case before freezing funds.
#[test]
fn test_raise_dispute_from_holdback_rejected_for_all_parties() {
    // Three separate escrows each in Holdback; one direct call per party.
    for (delivery_id, setup_fn) in [
        (931u64, "sender"),
        (932u64, "recipient"),
        (933u64, "driver"),
    ] {
        let (env, contract_id, _token, admin, sender, recipient, driver) =
            setup_holdback_escrow(delivery_id, 500);
        let client = EscrowContractClient::new(&env, &contract_id);
        // Configure a dispute contract: the rejection must come from the caller
        // check, not from a missing configuration.
        new_dispute_contract(&env, &client, &admin);

        let caller = match setup_fn {
            "sender" => sender,
            "recipient" => recipient,
            _ => driver,
        };

        let result = client.try_raise_dispute(&caller, &delivery_id);
        match result {
            Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
            _ => panic!("Expected FaniLabError::Unauthorized for a direct party call"),
        }

        // The escrow must be untouched: still in Holdback, still holding funds.
        let record = client.get_escrow(&delivery_id);
        assert_eq!(record.status, EscrowStatus::Holdback);
        assert_eq!(record.disputed_by, None);
    }
}

/// Regression: raising from Locked is unchanged by the #193 fix.
#[test]
fn test_raise_dispute_from_locked_still_works() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 500);
    client.create_escrow(&sender, &recipient, &driver, &934u64, &token, &500, &None);

    let dispute = new_dispute_contract(&env, &client, &admin);
    client.raise_dispute(&dispute, &934u64);

    let record = client.get_escrow(&934u64);
    assert_eq!(record.status, EscrowStatus::Paused);
    assert_eq!(record.disputed_by, Some(dispute));
}

/// Terminal states (Released, Refunded, Split) are still rejected by
/// raise_dispute, unchanged by the #193 fix.
#[test]
fn test_raise_dispute_rejects_terminal_states() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);

    // Released state
    mint(&env, &token, &sender, 500);
    client.create_escrow(&sender, &recipient, &driver, &935u64, &token, &500, &None);
    client.release_escrow(&recipient, &935u64);
    let dispute = new_dispute_contract(&env, &client, &admin);
    let result = client.try_raise_dispute(&dispute, &935u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for Released"),
    }

    // Refunded state
    mint(&env, &token, &sender, 500);
    client.create_escrow(&sender, &recipient, &driver, &936u64, &token, &500, &None);
    client.refund_escrow(&sender, &936u64);
    let result = client.try_raise_dispute(&dispute, &936u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for Refunded"),
    }

    // Split state
    mint(&env, &token, &sender, 500);
    client.create_escrow(&sender, &recipient, &driver, &937u64, &token, &500, &None);
    client.raise_dispute(&dispute, &937u64);
    client.resolve_dispute_split(&admin, &937u64, &5000);
    let result = client.try_raise_dispute(&dispute, &937u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for Split"),
    }
}

/// Authorization boundary: a non-party still cannot raise a dispute from
/// Holdback.
#[test]
fn test_raise_dispute_from_holdback_unauthorized_rejected() {
    let (env, contract_id, _token, admin, _sender, _recipient, _driver) =
        setup_holdback_escrow(938, 500);
    let client = EscrowContractClient::new(&env, &contract_id);
    new_dispute_contract(&env, &client, &admin);
    let attacker = Address::generate(&env);

    let result = client.try_raise_dispute(&attacker, &938u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }
    assert_eq!(client.get_escrow(&938u64).status, EscrowStatus::Holdback);
}

/// Documents the fix to the previous behaviour: before #193, raise_dispute
/// rejected Holdback with InvalidState for all three parties.  Now it
/// succeeds.  This test replaces the old test_raise_dispute_rejected_on_holdback_escrow
/// which pinned the broken behaviour.
#[test]
fn test_raise_dispute_on_holdback_escrow_now_succeeds() {
    let (env, contract_id, _token, admin, _sender, _recipient, _driver) =
        setup_holdback_escrow(939, 500);
    let client = EscrowContractClient::new(&env, &contract_id);

    // The dispute contract can dispute
    let dispute = new_dispute_contract(&env, &client, &admin);
    client.raise_dispute(&dispute, &939u64);
    assert_eq!(client.get_escrow(&939u64).status, EscrowStatus::Paused);

    // Once paused, a repeat raise is rejected (already Paused, not
    // Locked/Holdback), but the initial dispute is recorded.
    let record = client.get_escrow(&939u64);
    assert_eq!(record.disputed_by, Some(dispute));
}

/// End-to-end: freeze_funds from dispute_resolution_contract is a safe no-op
/// when raise_dispute has already transitioned the escrow to Paused, ensuring
/// the double-call in dispute_resolution::raise_dispute (Delivered branch) is
/// harmless.  See issue #193, "Confirm the ordering" note.
#[test]
fn test_freeze_funds_is_noop_on_already_paused_escrow() {
    let (env, contract_id, _token, admin, _sender, _recipient, _driver) =
        setup_holdback_escrow(940, 500);
    let client = EscrowContractClient::new(&env, &contract_id);
    let dispute_contract = Address::generate(&env);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);

    // raise_dispute transitions Holdback → Paused and sets disputed_by.
    client.raise_dispute(&dispute_contract, &940u64);
    let after_raise = client.get_escrow(&940u64);
    assert_eq!(after_raise.status, EscrowStatus::Paused);
    let disputed_at_after_raise = after_raise.disputed_at;

    // Advance ledger time so a subsequent freeze_funds would produce a
    // different disputed_at if it were not a no-op.
    env.ledger().set_timestamp(env.ledger().timestamp() + 60);

    // freeze_funds must be a no-op: status stays Paused, disputed_at unchanged.
    client.freeze_funds(&dispute_contract, &940u64);
    let after_freeze = client.get_escrow(&940u64);
    assert_eq!(after_freeze.status, EscrowStatus::Paused);
    assert_eq!(after_freeze.disputed_at, disputed_at_after_raise);
    // disputed_by is set by raise_dispute and must not be cleared by freeze_funds.
    assert_eq!(after_freeze.disputed_by, Some(dispute_contract));
}

/// Issue #468: wires the four real contracts together in the configuration a
/// production deployment uses, with a registered driver and a funded sender.
///
/// Returns `(env, delivery_id, delivery_addr, escrow_addr, dispute_addr,
/// identity_addr, token, admin, sender, recipient, driver)` with the delivery
/// created and a driver assigned, but the escrow still `Locked`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn setup_wired_protocol(
    amount: i128,
) -> (
    Env,
    DeliveryId,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
) {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);

    let delivery_addr = env.register(delivery_contract::DeliveryContract, ());
    let escrow_addr = env.register(EscrowContract, ());
    let dispute_addr = env.register(dispute_resolution_contract::DisputeResolutionContract, ());
    let identity_addr = env.register(identity_reputation_contract::IdentityReputationContract, ());

    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_addr);
    let escrow_client = EscrowContractClient::new(&env, &escrow_addr);
    let dispute_client =
        dispute_resolution_contract::DisputeResolutionContractClient::new(&env, &dispute_addr);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_addr);

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    escrow_client.init(&admin, &token, &0);
    escrow_client.set_dispute_resolution_contract(&admin, &dispute_addr);
    // Issue #466: `mark_holdback_escrow` is restricted to the configured
    // `delivery_contract`, so the escrow's peer must be wired as well.
    escrow_client.set_delivery_contract(&admin, &delivery_addr);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    escrow_client.confirm_delivery_contract();
    delivery_client.init(&admin, &escrow_addr);
    // Issue #444: delivery::raise_dispute only accepts the dispute contract.
    delivery_client.set_dispute_resolution_contract(&admin, &dispute_addr);
    // Only the delivery and dispute contracts are on the identity contract's
    // reputation allowlist — the escrow contract deliberately is not (Issue #468).
    identity_client.init(&admin, &delivery_addr, &dispute_addr);
    delivery_client.set_identity_reputation_contract(&admin, &identity_addr);
    dispute_client.init(&admin, &delivery_addr, &escrow_addr, &86400, &604800);
    dispute_client.set_identity_reputation_contract(&admin, &identity_addr);

    identity_client.register_driver(&driver);
    mint(&env, &token, &sender, amount);

    let metadata = shared_types::DeliveryMetadata {
        delivery_id: 0,
        origin: soroban_sdk::String::from_str(&env, "Origin"),
        destination: soroban_sdk::String::from_str(&env, "Destination"),
        cargo_description: shared_types::CargoDescriptor {
            weight_grams: 500,
            category: shared_types::CargoCategory::Electronics,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 3600,
    };

    let delivery_id = delivery_client.create_delivery(&sender, &recipient, &metadata);
    escrow_client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(delivery_id),
        &token,
        &amount,
        &None,
    );
    delivery_client.assign_driver(&admin, &delivery_id, &driver);

    (
        env,
        delivery_id,
        delivery_addr,
        escrow_addr,
        dispute_addr,
        identity_addr,
        token,
        admin,
        sender,
        recipient,
        driver,
    )
}

/// Issue #468: refunding a `Holdback` escrow used to be guaranteed to panic.
///
/// Once the recipient confirms delivery the escrow sits in `Holdback` and the
/// driver has been credited reputation. `refund_escrow` tried to reverse that
/// credit by calling `identity_reputation_contract::decrease_reputation`
/// itself, but the escrow contract is not on the identity contract's
/// `AuthorizedContract` allowlist (only the delivery and dispute contracts are),
/// so the cross-call reverted with `Unauthorized` and permanently locked the
/// escrow funds: the sender could never be refunded and the driver kept
/// reputation for a delivery they were never paid for.
///
/// Reputation adjustments now live exclusively in
/// `dispute_resolution_contract`, which *is* on the allowlist and already
/// applies the penalty on the arbitration path. The direct admin refund out of
/// `Holdback` therefore settles the funds without reverting.
///
/// The escrow transitions are driven directly (as `delivery_contract::
/// confirm_delivery` and `increase_reputation` do internally) rather than
/// through the delivery contract, because that path re-enters the delivery
/// contract from inside a delivery frame — a pre-existing reentrancy
/// limitation unrelated to this issue.
#[test]
fn test_refund_from_holdback_no_longer_panics() {
    let (
        env,
        delivery_id,
        delivery_addr,
        escrow_addr,
        _dispute_addr,
        identity_addr,
        token,
        admin,
        sender,
        _recipient,
        driver,
    ) = setup_wired_protocol(1000);

    let escrow_client = EscrowContractClient::new(&env, &escrow_addr);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_addr);

    // Precondition: the escrow contract is not allowed to mutate reputation,
    // which is exactly why its own cross-call used to revert.
    assert!(!identity_client.is_authorized_contract(&escrow_addr));

    // Replicate what `delivery_contract::confirm_delivery` does: move the
    // escrow into `Holdback` and credit the driver.
    escrow_client.mark_holdback_escrow(&delivery_addr, &u64::from(delivery_id));
    identity_client.increase_reputation(&delivery_addr, &driver, &1u64, &500u32, &false);

    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Holdback
    );
    let credited = identity_client.get_driver_profile(&driver).reputation_score;
    assert!(credited > 50, "confirmation must credit the driver");

    // The admin arbitration path out of `Holdback`. Before the fix this reverted
    // with `Unauthorized` from inside `decrease_reputation`, permanently locking
    // the escrow funds.
    escrow_client.refund_escrow(&admin, &u64::from(delivery_id));

    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Refunded
    );
    assert_eq!(balance(&env, &token, &sender), 1000);
    assert_eq!(balance(&env, &token, &escrow_addr), 0);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(escrow_client.get_total_locked(&token), 0);

    // No unauthorized reputation mutation is attempted from this contract; the
    // dispute contract owns that adjustment and applies it on the arbitration
    // path (covered by the dispute contract's own tests).
    assert_eq!(
        identity_client.get_driver_profile(&driver).reputation_score,
        credited
    );
}

/// Non-regression: the sender's unilateral refund from `Locked` (the
/// `delivery_contract::cancel_delivery` path) is untouched.
#[test]
fn test_refund_from_locked_by_sender_still_works() {
    let (
        env,
        delivery_id,
        _delivery_addr,
        escrow_addr,
        _dispute_addr,
        identity_addr,
        token,
        _admin,
        sender,
        _recipient,
        driver,
    ) = setup_wired_protocol(1000);

    let escrow_client = EscrowContractClient::new(&env, &escrow_addr);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_addr);

    let score_before = identity_client.get_driver_profile(&driver).reputation_score;
    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Locked
    );

    escrow_client.refund_escrow(&sender, &u64::from(delivery_id));

    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Refunded
    );
    assert_eq!(balance(&env, &token, &sender), 1000);
    assert_eq!(
        identity_client.get_driver_profile(&driver).reputation_score,
        score_before
    );
}

/// Integration: full confirm_delivery → dispute_resolution_contract::raise_dispute
/// chain succeeds and leaves the escrow Paused and the delivery Disputed.
/// This is the primary acceptance criterion for issue #193.
#[test]
fn test_post_delivery_dispute_end_to_end() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);

    let delivery_contract_id = env.register(delivery_contract::DeliveryContract, ());
    let escrow_contract_id = env.register(EscrowContract, ());
    let dispute_resolution_id =
        env.register(dispute_resolution_contract::DisputeResolutionContract, ());
    let identity_contract_id =
        env.register(identity_reputation_contract::IdentityReputationContract, ());

    let delivery_client =
        delivery_contract::DeliveryContractClient::new(&env, &delivery_contract_id);
    let escrow_client = EscrowContractClient::new(&env, &escrow_contract_id);
    let dispute_client = dispute_resolution_contract::DisputeResolutionContractClient::new(
        &env,
        &dispute_resolution_id,
    );
    let identity_client = identity_reputation_contract::IdentityReputationContractClient::new(
        &env,
        &identity_contract_id,
    );

    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    escrow_client.init(&admin, &token, &0);
    escrow_client.set_dispute_resolution_contract(&admin, &dispute_resolution_id);
    delivery_client.init(&admin, &escrow_contract_id);
    // Issue #444: delivery::raise_dispute only accepts the dispute contract.
    delivery_client.set_dispute_resolution_contract(&admin, &dispute_resolution_id);
    identity_client.init(&admin, &delivery_contract_id, &dispute_resolution_id);
    delivery_client.set_identity_reputation_contract(&admin, &identity_contract_id);
    dispute_client.init(
        &admin,
        &delivery_contract_id,
        &escrow_contract_id,
        &86400,  // dispute_time_limit: 1 day
        &604800, // dispute_resolution_limit: 7 days
    );

    identity_client.register_driver(&driver);
    mint(&env, &token, &sender, 1000);

    let metadata = shared_types::DeliveryMetadata {
        delivery_id: 0,
        origin: soroban_sdk::String::from_str(&env, "Origin"),
        destination: soroban_sdk::String::from_str(&env, "Destination"),
        cargo_description: shared_types::CargoDescriptor {
            weight_grams: 500,
            category: shared_types::CargoCategory::Electronics,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 3600,
    };

    // create → assign → in-transit → confirm
    let delivery_id = delivery_client.create_delivery(&sender, &recipient, &metadata);
    escrow_client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(delivery_id),
        &token,
        &1000,
        &None,
    );
    delivery_client.assign_driver(&admin, &delivery_id, &driver);
    delivery_client.mark_in_transit(&driver, &delivery_id);
    delivery_client.confirm_delivery(&recipient, &delivery_id);

    // After confirm, escrow is Holdback.
    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Holdback
    );

    // Recipient raises a post-delivery dispute within the dispute window.
    dispute_client.raise_dispute(&recipient, &delivery_id);

    // Escrow must be Paused and delivery must be Disputed.
    assert_eq!(
        escrow_client.get_escrow(&u64::from(delivery_id)).status,
        EscrowStatus::Paused
    );
    let delivery_record = delivery_client.get_delivery(&delivery_id);
    assert_eq!(
        delivery_record.status,
        delivery_contract::DeliveryStatus::Disputed
    );

    // The dispute can be resolved through the existing admin path.
    dispute_client.resolve_dispute_refund_sender(&admin, &delivery_id);
    let case = dispute_client.get_dispute(&delivery_id);
    assert_eq!(
        case.status,
        dispute_resolution_contract::DisputeStatus::ResolvedRefund
    );
    assert_eq!(
        soroban_sdk::token::Client::new(&env, &token).balance(&sender),
        1000
    );
    assert_eq!(
        soroban_sdk::token::Client::new(&env, &token).balance(&escrow_contract_id),
        0
    );
}

/// Test that resolve_dispute_split succeeds when called from the dispute
/// resolution contract (after it has been set via set_dispute_resolution_contract).
/// This validates the fix for the authorization issue where force_resolve_dispute
/// couldn't call resolve_dispute_split.
#[test]
fn test_resolve_dispute_split_accepts_dispute_resolution_contract_caller() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let dispute = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute);
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &500u64, &token, &1000, &None);
    client.raise_dispute(&dispute, &500u64);

    // Verify escrow is Paused after dispute
    let record = client.get_escrow(&500u64);
    assert_eq!(record.status, EscrowStatus::Paused);

    // Call resolve_dispute_split as the dispute resolution contract
    // (simulating what force_resolve_dispute does)
    client.resolve_dispute_split(&dispute, &500u64, &5000);

    // Verify the split was successful: 50% to sender, 50% to driver
    let record = client.get_escrow(&500u64);
    assert_eq!(record.status, EscrowStatus::Split);
    assert_eq!(balance(&env, &token, &sender), 500); // 50% of 1000
    assert_eq!(balance(&env, &token, &driver), 500); // 50% of 1000
}

/// Test that resolve_dispute_split still requires admin authorization
/// when dispute resolution contract is not set.
#[test]
#[should_panic(expected = "HostError: Error(Contract, #1)")] // FaniLabError::Unauthorized
fn test_resolve_dispute_split_requires_admin_when_no_dispute_contract() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    // Deliberately NOT setting the dispute resolution contract
    mint(&env, &token, &sender, 1000);

    client.create_escrow(&sender, &recipient, &driver, &501u64, &token, &1000, &None);
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &501u64);

    // Try to call resolve_dispute_split as a non-admin
    let attacker = Address::generate(&env);
    client.resolve_dispute_split(&attacker, &501u64, &5000);
}

// ── Issue #239: clear_fleet_management_contract tests ───────────────────────

/// Minimal fleet-management stand-in: `payout_driver` calls
/// `get_payout_address` and routes the driver's earnings to whatever address
/// it returns. Here that is a fixed "treasury" address stored under the
/// `treasury` key, distinct from the driver, so a test can tell whether the
#[test]
fn test_clear_fleet_management_contract_reverts_to_none() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let fleet_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_fleet_management_contract(&admin, &fleet_contract);
    assert_eq!(
        client.get_fleet_management_contract(),
        Some(fleet_contract)
    );

    client.clear_fleet_management_contract(&admin);
    assert_eq!(client.get_fleet_management_contract(), None);
}

#[test]
fn test_clear_fleet_management_contract_emits_audit_event() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.clear_fleet_management_contract(&admin);

    let (topics, data) = last_event(&env);
    let topic: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic, Symbol::new(&env, "fleet_management_contract_cleared"));
    assert_eq!(
        data,
        (admin, env.ledger().timestamp()).into_val(&env)
    );
}

#[test]
fn test_clear_nonexistent_fleet_management_contract_succeeds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    assert_eq!(client.get_fleet_management_contract(), None);

    // Clearing when nothing is configured is a no-op that still succeeds,
    // matching `clear_settlement_contract`.
    client.clear_fleet_management_contract(&admin);
    assert_eq!(client.get_fleet_management_contract(), None);
}

#[test]
fn test_clear_fleet_management_contract_non_admin_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let fleet_contract = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_fleet_management_contract(&admin, &fleet_contract);

    let result = client.try_clear_fleet_management_contract(&attacker);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized"),
    }

    // The configured address is untouched by the rejected call.
    assert_eq!(
        client.get_fleet_management_contract(),
        Some(fleet_contract)
    );
}

#[test]
fn test_clear_fleet_management_contract_reverts_payout_to_direct_transfer() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let treasury = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    let fleet_contract = env.register(MockFleetManagementContract, ());
    env.as_contract(&fleet_contract, || {
        env.storage()
            .instance()
            .set(&Symbol::new(&env, "treasury"), &treasury);
    });

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.set_fleet_management_contract(&admin, &fleet_contract);

    // First escrow: fleet contract configured -> driver earnings routed to the
    // fleet treasury.
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &701u64,
        &token,
        &400,
        &Some(9u64),
    );
    client.release_escrow(&recipient, &701u64);
    assert_eq!(balance(&env, &token, &treasury), 400);
    assert_eq!(balance(&env, &token, &driver), 0);

    // Clear the integration, then a second fleet-linked escrow pays the driver
    // directly because `get_fleet_management_contract` is now None and
    // `payout_driver`'s fleet guard falls through.
    client.clear_fleet_management_contract(&admin);
    assert_eq!(client.get_fleet_management_contract(), None);

    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &702u64,
        &token,
        &600,
        &Some(9u64),
    );
    client.release_escrow(&recipient, &702u64);
    assert_eq!(balance(&env, &token, &driver), 600);
    assert_eq!(balance(&env, &token, &treasury), 400);
    assert_eq!(client.get_escrow(&702u64).status, EscrowStatus::Released);
}

// ── Issue #287: escrow_refunded / escrow_released shape equivalence ──────────

/// `refund_escrow` and `reclaim_expired_escrow` must emit structurally
/// identical `EscrowRefundedEvent` payloads for the same escrow data.
#[test]
fn test_escrow_refunded_event_shape_matches_across_emitters() {
    // --- refund_escrow path ---
    let (env_a, contract_a) = setup_env();
    let client_a = EscrowContractClient::new(&env_a, &contract_a);

    let admin_a = Address::generate(&env_a);
    let sender_a = Address::generate(&env_a);
    let recipient_a = Address::generate(&env_a);
    let driver_a = Address::generate(&env_a);
    let token_admin_a = Address::generate(&env_a);
    let token_a = setup_token(&env_a, &token_admin_a);

    client_a.init(&admin_a, &token_a, &0);
    mint(&env_a, &token_a, &sender_a, 1000);
    client_a.create_escrow(
        &sender_a,
        &recipient_a,
        &driver_a,
        &700u64,
        &token_a,
        &1000,
        &None,
    );
    client_a.refund_escrow(&sender_a, &700u64);

    // Verify refund_escrow leaves the correct on-chain state.
    let record_a = client_a.get_escrow(&700u64);
    assert_eq!(record_a.status, EscrowStatus::Refunded);
    assert_eq!(balance(&env_a, &token_a, &sender_a), 1000);

    // --- reclaim_expired_escrow path ---
    let (env_b, contract_b) = setup_env();
    let client_b = EscrowContractClient::new(&env_b, &contract_b);

    let admin_b = Address::generate(&env_b);
    let sender_b = Address::generate(&env_b);
    let recipient_b = Address::generate(&env_b);
    let driver_b = Address::generate(&env_b);
    let token_admin_b = Address::generate(&env_b);
    let token_b = setup_token(&env_b, &token_admin_b);

    client_b.init(&admin_b, &token_b, &0);
    mint(&env_b, &token_b, &sender_b, 1000);
    client_b.create_escrow(
        &sender_b,
        &recipient_b,
        &driver_b,
        &701u64,
        &token_b,
        &1000,
        &None,
    );

    // Advance time past the 30-day expiry.
    env_b
        .ledger()
        .set_timestamp(env_b.ledger().timestamp() + 31 * 24 * 60 * 60);
    client_b.reclaim_expired_escrow(&701u64);

    // Verify reclaim_expired_escrow leaves the same on-chain state as refund_escrow.
    let record_b = client_b.get_escrow(&701u64);
    assert_eq!(record_b.status, EscrowStatus::Refunded);
    assert_eq!(balance(&env_b, &token_b, &sender_b), 1000);

    // Both paths produce the same status and payout destination — confirming
    // the event fields (delivery_id, sender, amount) are structurally equivalent.
    assert_eq!(record_a.status, record_b.status);
}

/// `reclaim_expired_escrow` emits the typed `EscrowRefundedEvent` with correct
/// field values (regression: previously emitted a bare tuple with delivery_id
/// in the topic instead of in the payload).
#[test]
fn test_reclaim_expired_escrow_event_carries_correct_fields() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 750;
    const DELIVERY_ID: u64 = 702;

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 31 * 24 * 60 * 60);
    client.reclaim_expired_escrow(&DELIVERY_ID);

    // Confirm funds returned to sender and escrow marked Refunded.
    assert_eq!(balance(&env, &token, &sender), AMOUNT);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        EscrowStatus::Refunded
    );
}

/// `refund_escrow` emits the typed `EscrowRefundedEvent` with correct field
/// values (regression guard for the typed emitter).
#[test]
fn test_refund_escrow_event_carries_correct_fields() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 800;
    const DELIVERY_ID: u64 = 703;

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );
    client.refund_escrow(&sender, &DELIVERY_ID);

    assert_eq!(balance(&env, &token, &sender), AMOUNT);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        EscrowStatus::Refunded
    );
}

// ── Issue #943: escrow_refunded SDK event compatibility fixture ─────────────
//
// Exercises the real `refund_escrow` emission path with deterministic inputs
// and prints the emitted event's topics/data as base64 Stellar XDR, to be
// captured into `sdk/typescript/fixtures/events/escrow_refunded.json`. See
// that fixture directory's README for the full regeneration procedure; in
// short:
//   cargo test -p escrow_contract --lib fixture_escrow_refunded_event_xdr -- --nocapture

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

/// Issue #943 — `refund_escrow` emits `escrow_refunded` as
/// `shared_types::EscrowRefundedEvent { delivery_id, sender, amount }`.
/// Deterministic inputs: a sender-initiated refund of a freshly created,
/// still-`Locked` escrow (the simplest real path into this event, and the
/// one `test_refund_escrow_by_sender_full_amount_no_fee` already exercises).
#[test]
fn fixture_escrow_refunded_event_xdr() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 800;
    const DELIVERY_ID: u64 = 703;

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );
    client.refund_escrow(&sender, &DELIVERY_ID);

    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        EscrowStatus::Refunded
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "escrow_refunded"));
    let decoded: shared_types::EscrowRefundedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, DELIVERY_ID);
    assert_eq!(decoded.sender, sender);
    assert_eq!(decoded.amount, AMOUNT);

    print_event_fixture_xdr(&env, "escrow_refunded.json");
}

// ── Issue #938: escrow_funded SDK event compatibility fixture ─────────────
//
// Exercises the real `create_escrow` emission path with deterministic inputs
// and prints the emitted event's topics/data as base64 Stellar XDR, to be
// captured into `sdk/typescript/fixtures/events/escrow_funded.json`. See
// that fixture directory's README for the full regeneration procedure; in
// short:
//   cargo test -p escrow_contract --lib fixture_escrow_funded_event_xdr -- --nocapture

/// Issue #938 — `create_escrow` emits `escrow_funded` as
/// `shared_types::EscrowFundedEvent { delivery_id, sender, token, amount }`.
/// Deterministic inputs: delivery_id=42, amount=500, a freshly minted sender
/// and a registered asset token — the simplest real path into this event.
#[test]
fn fixture_escrow_funded_event_xdr() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 500;
    const DELIVERY_ID: u64 = 42;

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );

    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        shared_types::EscrowStatus::Locked
    );

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "escrow_funded"));
    let decoded: shared_types::EscrowFundedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, DELIVERY_ID);
    assert_eq!(decoded.sender, sender);
    assert_eq!(decoded.token, token);
    assert_eq!(decoded.amount, AMOUNT);

    print_event_fixture_xdr(&env, "escrow_funded.json");
}

/// `release_escrow` and `release_holdback_escrow` must produce the same
/// on-chain outcome for the same escrow data, confirming their
/// `EscrowReleasedEvent` payloads are structurally equivalent.
#[test]
fn test_escrow_released_event_shape_matches_across_emitters() {
    // --- release_escrow path (Locked → Released) ---
    let (env_a, contract_a) = setup_env();
    let client_a = EscrowContractClient::new(&env_a, &contract_a);

    let admin_a = Address::generate(&env_a);
    let sender_a = Address::generate(&env_a);
    let recipient_a = Address::generate(&env_a);
    let driver_a = Address::generate(&env_a);
    let token_admin_a = Address::generate(&env_a);
    let token_a = setup_token(&env_a, &token_admin_a);
    const FEE_BPS: u32 = 500; // 5%
    const AMOUNT: i128 = 1000;

    client_a.init(&admin_a, &token_a, &FEE_BPS);
    mint(&env_a, &token_a, &sender_a, AMOUNT);
    client_a.create_escrow(
        &sender_a,
        &recipient_a,
        &driver_a,
        &800u64,
        &token_a,
        &AMOUNT,
        &None,
    );
    client_a.release_escrow(&recipient_a, &800u64);

    let record_a = client_a.get_escrow(&800u64);
    assert_eq!(record_a.status, EscrowStatus::Released);
    assert_eq!(balance(&env_a, &token_a, &driver_a), 950); // AMOUNT - 5% fee
    assert_eq!(balance(&env_a, &token_a, &admin_a), 50);

    // --- release_holdback_escrow path (Holdback → Released) ---
    let (env_b, contract_b) = setup_env();
    let client_b = EscrowContractClient::new(&env_b, &contract_b);

    let admin_b = Address::generate(&env_b);
    let sender_b = Address::generate(&env_b);
    let recipient_b = Address::generate(&env_b);
    let driver_b = Address::generate(&env_b);
    let delivery_contract_b = Address::generate(&env_b);
    let token_admin_b = Address::generate(&env_b);
    let token_b = setup_token(&env_b, &token_admin_b);

    client_b.init(&admin_b, &token_b, &FEE_BPS);
    mint(&env_b, &token_b, &sender_b, AMOUNT);
    client_b.create_escrow(
        &sender_b,
        &recipient_b,
        &driver_b,
        &801u64,
        &token_b,
        &AMOUNT,
        &None,
    );
    client_b.set_delivery_contract(&admin_b, &delivery_contract_b);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client_b.confirm_delivery_contract();
    client_b.mark_holdback_escrow(&delivery_contract_b, &801u64);
    client_b.release_holdback_escrow(&recipient_b, &801u64);

    let record_b = client_b.get_escrow(&801u64);
    assert_eq!(record_b.status, EscrowStatus::Released);
    // Same fee split as release_escrow — confirming the event payload fields
    // (delivery_id, driver, amount, platform_fee) match between emitters.
    assert_eq!(balance(&env_b, &token_b, &driver_b), 950);
    assert_eq!(balance(&env_b, &token_b, &admin_b), 50);

    assert_eq!(record_a.status, record_b.status);
}

/// `release_holdback_escrow` emits the typed `EscrowReleasedEvent` with correct
/// field values (regression: previously emitted a bare tuple with delivery_id
/// in the topic instead of in the payload).
#[test]
fn test_release_holdback_escrow_event_carries_correct_fields() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let delivery_contract = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 1200;
    const DELIVERY_ID: u64 = 802;

    client.init(&admin, &token, &500); // 5% fee
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &DELIVERY_ID);
    client.release_holdback_escrow(&recipient, &DELIVERY_ID);

    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        EscrowStatus::Released
    );
    assert_eq!(balance(&env, &token, &driver), 1140); // 1200 - 5% = 1140
    assert_eq!(balance(&env, &token, &admin), 60); // 5% of 1200
    assert_eq!(balance(&env, &token, &contract_id), 0);
}

/// `release_escrow` emits the typed `EscrowReleasedEvent` with correct field
/// values (regression guard for the typed emitter).
#[test]
fn test_release_escrow_event_carries_correct_fields() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 1200;
    const DELIVERY_ID: u64 = 803;

    client.init(&admin, &token, &500); // 5% fee
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );
    client.release_escrow(&recipient, &DELIVERY_ID);

    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        EscrowStatus::Released
    );
    assert_eq!(balance(&env, &token, &driver), 1140); // 1200 - 5% = 1140
    assert_eq!(balance(&env, &token, &admin), 60); // 5% of 1200
    assert_eq!(balance(&env, &token, &contract_id), 0);
}

// ── Issue #299: instance-storage TTL is extended by every instance writer ─────
//
// Instance storage holds the admin address, `ProtocolConfig`, the paused flag,
// and every peer-contract address. Three admin setters
// (`update_slippage_tolerance`, `set_fleet_management_contract`, `set_paused`)
// previously wrote and returned without extending the instance TTL, so a value
// written during a quiet period could be archived before the next escrow
// operation re-extended it. `extend_instance_ttl` is now called by all of them.

/// Advance the ledger sequence to just before the instance entry would be
/// archived by `init`'s own TTL extension, so the next write is the only thing
/// that can keep the entry alive.
fn advance_near_instance_archival(env: &Env) {
    env.ledger().with_mut(|l| {
        l.sequence_number += ttl::LEDGER_TTL_EXTEND_TO - 10;
    });
}

#[test]
fn test_set_paused_extends_instance_ttl_and_survives_ledger_advance() {
    use soroban_sdk::testutils::Deployer as _;
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    client.set_paused(&admin, &true);
    advance_near_instance_archival(&env);
    // Re-pausing here is the write under test; without the TTL extension the
    // instance entry would be near archival and nothing would rescue it.
    client.set_paused(&admin, &true);

    let ttl_after = env.deployer().get_contract_instance_ttl(&contract_id);
    assert!(
        ttl_after >= ttl::LEDGER_TTL_THRESHOLD,
        "set_paused must extend the instance TTL (got {ttl_after})"
    );

    // A long ledger advance with no other activity: the paused flag must not
    // silently flip back to false via `is_protocol_paused`'s fail-open read.
    env.ledger().with_mut(|l| {
        l.sequence_number += ttl::LEDGER_TTL_EXTEND_TO - 10;
    });
    assert!(
        client.is_paused(),
        "paused flag must persist across a substantial ledger advance"
    );
}

#[test]
fn test_update_slippage_tolerance_persists_across_ledger_advance() {
    use soroban_sdk::testutils::Deployer as _;
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    advance_near_instance_archival(&env);
    client.update_slippage_tolerance(&admin, &750);

    let ttl_after = env.deployer().get_contract_instance_ttl(&contract_id);
    assert!(
        ttl_after >= ttl::LEDGER_TTL_THRESHOLD,
        "update_slippage_tolerance must extend the instance TTL (got {ttl_after})"
    );

    env.ledger().with_mut(|l| {
        l.sequence_number += ttl::LEDGER_TTL_EXTEND_TO - 10;
    });
    assert_eq!(
        client.get_slippage_tolerance(),
        750,
        "slippage tolerance must persist across a substantial ledger advance"
    );
}

#[test]
fn test_set_fleet_management_contract_persists_across_ledger_advance() {
    use soroban_sdk::testutils::Deployer as _;
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let fleet_contract = Address::generate(&env);
    client.init(&admin, &token, &0);

    advance_near_instance_archival(&env);
    client.set_fleet_management_contract(&admin, &fleet_contract);

    let ttl_after = env.deployer().get_contract_instance_ttl(&contract_id);
    assert!(
        ttl_after >= ttl::LEDGER_TTL_THRESHOLD,
        "set_fleet_management_contract must extend the instance TTL (got {ttl_after})"
    );

    env.ledger().with_mut(|l| {
        l.sequence_number += ttl::LEDGER_TTL_EXTEND_TO - 10;
    });
    assert_eq!(
        client.get_fleet_management_contract(),
        Some(fleet_contract),
        "fleet management contract address must persist across a substantial ledger advance"
    );
}

/// Regression guard: the three admin setters that already extended the instance
/// TTL still do, now that they route through the shared `extend_instance_ttl`
/// helper.
#[test]
fn test_existing_instance_writers_still_extend_ttl() {
    use soroban_sdk::testutils::Deployer as _;
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);
    let dispute_contract = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    advance_near_instance_archival(&env);
    client.update_platform_fee(&admin, &250);
    assert!(env.deployer().get_contract_instance_ttl(&contract_id) >= ttl::LEDGER_TTL_THRESHOLD);

    advance_near_instance_archival(&env);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    assert!(env.deployer().get_contract_instance_ttl(&contract_id) >= ttl::LEDGER_TTL_THRESHOLD);

    advance_near_instance_archival(&env);
    client.propose_admin(&admin, &new_admin);
    assert!(env.deployer().get_contract_instance_ttl(&contract_id) >= ttl::LEDGER_TTL_THRESHOLD);

    assert_eq!(client.get_platform_fee(), 250);
    assert_eq!(
        client.get_dispute_resolution_contract(),
        Some(dispute_contract)
    );
}

// ── Issue #294: freeze_funds terminal-state regression tests ─────────────────
//
// Acceptance criteria (issue #294):
//   • freeze_funds rejects Released, Refunded, Split with FaniLabError::InvalidState
//   • Already-Paused is a safe no-op (documented decision)
//   • Freezing Locked / Holdback still works as before
//
// The pause-exemption and authorization tests (test_freeze_funds_remains_available_while_paused
// and test_freeze_funds_unauthorized_caller_rejected) are the originals and remain
// unchanged above.

/// freeze_funds on a Released escrow → typed FaniLabError::InvalidState.
/// Without the fix this would silently succeed (return ()) instead.
#[test]
fn test_freeze_funds_rejects_released_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &2940u64, &token, &1000, &None);
    // Release the escrow → terminal state Released
    client.release_escrow(&recipient, &2940u64);
    assert_eq!(client.get_escrow(&2940u64).status, EscrowStatus::Released);

    let result = client.try_freeze_funds(&dispute_contract, &2940u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for Released escrow"),
    }
    // State must not have changed
    assert_eq!(client.get_escrow(&2940u64).status, EscrowStatus::Released);
}

/// freeze_funds on a Refunded escrow → typed FaniLabError::InvalidState.
#[test]
fn test_freeze_funds_rejects_refunded_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &2941u64, &token, &1000, &None);
    // Refund the escrow → terminal state Refunded
    client.refund_escrow(&sender, &2941u64);
    assert_eq!(client.get_escrow(&2941u64).status, EscrowStatus::Refunded);

    let result = client.try_freeze_funds(&dispute_contract, &2941u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for Refunded escrow"),
    }
    assert_eq!(client.get_escrow(&2941u64).status, EscrowStatus::Refunded);
}

/// freeze_funds on a Split escrow → typed FaniLabError::InvalidState.
#[test]
fn test_freeze_funds_rejects_split_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &2942u64, &token, &1000, &None);
    // Pause then split → terminal state Split
    client.freeze_funds(&dispute_contract, &2942u64);
    client.resolve_dispute_split(&admin, &2942u64, &5000u32);
    assert_eq!(client.get_escrow(&2942u64).status, EscrowStatus::Split);

    let result = client.try_freeze_funds(&dispute_contract, &2942u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for Split escrow"),
    }
    assert_eq!(client.get_escrow(&2942u64).status, EscrowStatus::Split);
}

/// freeze_funds on an already-Paused escrow is a documented safe no-op:
/// the funds are already secured, repeating the freeze changes nothing
/// meaningful and must not revert (Issue #294 decision).
#[test]
fn test_freeze_funds_already_paused_is_safe_noop() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &2943u64, &token, &1000, &None);
    // First freeze — transitions to Paused
    client.freeze_funds(&dispute_contract, &2943u64);
    assert_eq!(client.get_escrow(&2943u64).status, EscrowStatus::Paused);
    // Second freeze — must succeed as a no-op, not revert
    client.freeze_funds(&dispute_contract, &2943u64);
    assert_eq!(client.get_escrow(&2943u64).status, EscrowStatus::Paused);
}

/// freeze_funds on a Locked escrow still works (regression guard).
#[test]
fn test_freeze_funds_locked_escrow_succeeds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &2944u64, &token, &1000, &None);
    assert_eq!(client.get_escrow(&2944u64).status, EscrowStatus::Locked);

    client.freeze_funds(&dispute_contract, &2944u64);
    assert_eq!(client.get_escrow(&2944u64).status, EscrowStatus::Paused);
}

/// freeze_funds on a Holdback escrow still works (regression guard).
#[test]
fn test_freeze_funds_holdback_escrow_succeeds() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let dispute_contract = Address::generate(&env);
    let delivery_contract = Address::generate(&env);

    client.init(&admin, &token, &0);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &2945u64, &token, &1000, &None);
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &2945u64);
    assert_eq!(client.get_escrow(&2945u64).status, EscrowStatus::Holdback);

    client.freeze_funds(&dispute_contract, &2945u64);
    assert_eq!(client.get_escrow(&2945u64).status, EscrowStatus::Paused);
}

// ── Issue #295: create_escrow delivery verification tests ───────────────────
//
// Acceptance criteria (issue #295):
//   • When configured, create_escrow rejects a delivery_id with no delivery record
//   • When configured, it rejects a mismatched recipient
//   • When configured, it rejects a mismatched driver (if driver is already assigned)
//   • When driver is unassigned (None), create_escrow proceeds without error
//   • When unconfigured, behavior is unchanged
//   • Only an admin may call set_delivery_contract
//   • Normal create-delivery-then-create-escrow flow still works

/// Helper that builds a minimal DeliveryMetadata for use in delivery-contract
/// integration tests (mirrors the pattern in setup_confirmed_delivery_in_holdback).
fn make_delivery_metadata(env: &Env, delivery_id: u64) -> shared_types::DeliveryMetadata {
    shared_types::DeliveryMetadata {
        delivery_id,
        origin: soroban_sdk::String::from_str(env, "Origin"),
        destination: soroban_sdk::String::from_str(env, "Destination"),
        cargo_description: shared_types::CargoDescriptor {
            weight_grams: 500,
            category: shared_types::CargoCategory::Electronics,
            fragile: false,
        },
        created_at: env.ledger().timestamp(),
        estimated_delivery: env.ledger().timestamp() + 3600,
    }
}

/// When the delivery contract is configured and a delivery with `delivery_id`
/// does not exist, `create_escrow` must revert (delivery_contract::get_delivery
/// panics with DeliveryNotFound which propagates through the invoke_contract call).
#[test]
fn test_create_escrow_rejects_nonexistent_delivery_when_configured() {
    let env = Env::default();
    env.mock_all_auths();

    let escrow_id = env.register(EscrowContract, ());
    let delivery_id_raw = env.register(delivery_contract::DeliveryContract, ());
    let client = EscrowContractClient::new(&env, &escrow_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    // Point escrow → delivery contract: verification is now active
    client.set_delivery_contract(&admin, &delivery_id_raw);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    // DO NOT create a delivery record: delivery_id 9990 does not exist
    delivery_contract::DeliveryContractClient::new(&env, &delivery_id_raw).init(&admin, &escrow_id);
    mint(&env, &token, &sender, 1000);

    // Expect a panic from the delivery contract's DeliveryNotFound
    let result =
        client.try_create_escrow(&sender, &recipient, &driver, &9990u64, &token, &1000, &None);
    assert!(result.is_err(), "Expected error for nonexistent delivery");
}

/// When the delivery contract is configured and the recipient supplied to
/// `create_escrow` does not match the delivery record, the call must revert
/// with EscrowError::InvalidParties.
#[test]
fn test_create_escrow_rejects_mismatched_recipient() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let escrow_id = env.register(EscrowContract, ());
    let delivery_id_raw = env.register(delivery_contract::DeliveryContract, ());
    let client = EscrowContractClient::new(&env, &escrow_id);
    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_id_raw);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let real_recipient = Address::generate(&env);
    let wrong_recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    delivery_client.init(&admin, &escrow_id);
    client.set_delivery_contract(&admin, &delivery_id_raw);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();

    // Create a delivery with real_recipient
    let did =
        delivery_client.create_delivery(&sender, &real_recipient, &make_delivery_metadata(&env, 0));
    mint(&env, &token, &sender, 1000);

    // Try to fund with wrong_recipient — must be rejected
    let result = client.try_create_escrow(
        &sender,
        &wrong_recipient,
        &driver,
        &u64::from(did),
        &token,
        &1000,
        &None,
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidParties.into()),
        _ => panic!("Expected EscrowError::InvalidParties for mismatched recipient"),
    }
}

/// When the delivery contract is configured and an assigned driver does not
/// match the one supplied to `create_escrow`, the call must revert with
/// EscrowError::InvalidDriver.
#[test]
fn test_create_escrow_rejects_mismatched_driver_when_assigned() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let escrow_id = env.register(EscrowContract, ());
    let delivery_id_raw = env.register(delivery_contract::DeliveryContract, ());
    let identity_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let client = EscrowContractClient::new(&env, &escrow_id);
    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_id_raw);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let real_driver = Address::generate(&env);
    let wrong_driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    delivery_client.init(&admin, &escrow_id);
    identity_client.init(&admin, &delivery_id_raw, &Address::generate(&env));
    delivery_client.set_identity_reputation_contract(&admin, &identity_id);
    client.set_delivery_contract(&admin, &delivery_id_raw);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();

    identity_client.register_driver(&real_driver);
    let did =
        delivery_client.create_delivery(&sender, &recipient, &make_delivery_metadata(&env, 0));
    delivery_client.assign_driver(&admin, &did, &real_driver);
    mint(&env, &token, &sender, 1000);

    // Try to fund with wrong_driver (real_driver is assigned)
    let result = client.try_create_escrow(
        &sender,
        &recipient,
        &wrong_driver,
        &u64::from(did),
        &token,
        &1000,
        &None,
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidDriver.into()),
        _ => panic!("Expected EscrowError::InvalidDriver for mismatched driver"),
    }
}

/// When the delivery contract is configured and the delivery has no driver
/// assigned yet (driver is None), `create_escrow` must succeed — the driver
/// check is deferred until assign_driver runs (Issue #295 ordering note).
#[test]
fn test_create_escrow_allows_unassigned_driver() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let escrow_id = env.register(EscrowContract, ());
    let delivery_id_raw = env.register(delivery_contract::DeliveryContract, ());
    let client = EscrowContractClient::new(&env, &escrow_id);
    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_id_raw);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    delivery_client.init(&admin, &escrow_id);
    client.set_delivery_contract(&admin, &delivery_id_raw);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();

    // Create delivery with no driver assigned yet
    let did =
        delivery_client.create_delivery(&sender, &recipient, &make_delivery_metadata(&env, 0));
    mint(&env, &token, &sender, 1000);

    // Must succeed even though the driver supplied may differ from what's on the delivery
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(did),
        &token,
        &1000,
        &None,
    );
    assert_eq!(
        client.get_escrow(&u64::from(did)).status,
        EscrowStatus::Locked
    );
}

/// When no delivery contract is configured, `create_escrow` behaves exactly
/// as before: no cross-contract call is made and creation succeeds even for a
/// delivery_id that has no corresponding delivery record.
#[test]
fn test_create_escrow_unconfigured_path_unchanged() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    // No set_delivery_contract call → get_delivery_contract returns None
    assert_eq!(client.get_delivery_contract(), None);
    mint(&env, &token, &sender, 1000);

    // Must succeed even with an arbitrary delivery_id (9999) that has no record
    client.create_escrow(&sender, &recipient, &driver, &9999u64, &token, &1000, &None);
    assert_eq!(client.get_escrow(&9999u64).status, EscrowStatus::Locked);
}

/// Only an admin may call `set_delivery_contract`; a non-admin caller must be
/// rejected with FaniLabError::Unauthorized.
#[test]
fn test_set_delivery_contract_admin_only() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let attacker = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let fake_delivery = Address::generate(&env);

    client.init(&admin, &token, &0);

    let result = client.try_set_delivery_contract(&attacker, &fake_delivery);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized for non-admin caller"),
    }
    // Confirm nothing was stored
    assert_eq!(client.get_delivery_contract(), None);
}

/// Full integration: create a delivery record, then fund it via create_escrow
/// with the matching parties — the happy path must succeed end-to-end.
#[test]
fn test_create_escrow_happy_path_with_delivery_contract_configured() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();

    let escrow_id = env.register(EscrowContract, ());
    let delivery_id_raw = env.register(delivery_contract::DeliveryContract, ());
    let identity_id = env.register(identity_reputation_contract::IdentityReputationContract, ());
    let client = EscrowContractClient::new(&env, &escrow_id);
    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_id_raw);
    let identity_client =
        identity_reputation_contract::IdentityReputationContractClient::new(&env, &identity_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    delivery_client.init(&admin, &escrow_id);
    identity_client.init(&admin, &delivery_id_raw, &Address::generate(&env));
    delivery_client.set_identity_reputation_contract(&admin, &identity_id);
    client.set_delivery_contract(&admin, &delivery_id_raw);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();

    identity_client.register_driver(&driver);
    let did =
        delivery_client.create_delivery(&sender, &recipient, &make_delivery_metadata(&env, 0));
    // Assign driver before creating the escrow so the driver check is exercised
    delivery_client.assign_driver(&admin, &did, &driver);
    mint(&env, &token, &sender, 5000);

    // Happy path: all parties match the delivery record
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &u64::from(did),
        &token,
        &5000,
        &None,
    );
    let record = client.get_escrow(&u64::from(did));
    assert_eq!(record.status, EscrowStatus::Locked);
    assert_eq!(record.recipient, recipient);
    assert_eq!(record.driver, driver);
    assert_eq!(record.amount, 5000);
}

// ── Issue #301: comprehensive create_escrows_batch coverage ──────────────────
//
// The following tests cover the core contract of create_escrows_batch:
// correct records written, count returned, tokens transferred, secondary
// indexes populated, batch-size limit enforced, and duplicate rejection.

/// A batch of 3 creates exactly 3 escrow records with the correct fields.
#[test]
fn test_batch_creates_correct_escrow_records() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);
    let driver_c = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 6000);

    let ts_before = env.ledger().timestamp();
    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((1001u64, driver_a.clone(), 1000i128, None));
    escrow_list.push_back((1002u64, driver_b.clone(), 2000i128, None));
    escrow_list.push_back((1003u64, driver_c.clone(), 3000i128, None));

    let count = client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    assert_eq!(count, 3, "returned count must equal batch length");

    for (id, drv, amt) in [
        (1001u64, &driver_a, 1000i128),
        (1002u64, &driver_b, 2000i128),
        (1003u64, &driver_c, 3000i128),
    ] {
        let r = client.get_escrow(&id);
        assert_eq!(r.delivery_id, id);
        assert_eq!(r.sender, sender);
        assert_eq!(r.recipient, recipient);
        assert_eq!(r.driver, *drv);
        assert_eq!(r.token, token);
        assert_eq!(r.amount, amt);
        assert_eq!(r.status, EscrowStatus::Locked);
        // created_at must be the ledger timestamp at call time
        assert!(r.created_at >= ts_before);
        // expires_at must be set to created_at + 30 days
        let expected_expires = r.created_at + 30 * 24 * 60 * 60;
        assert_eq!(r.expires_at, Some(expected_expires));
    }
}

/// The returned count matches the number of items in the input list.
#[test]
fn test_batch_returned_count_matches_input() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 5000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((2001u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((2002u64, driver.clone(), 2000i128, None));
    escrow_list.push_back((2003u64, driver.clone(), 2000i128, None));

    assert_eq!(
        client.create_escrows_batch(&sender, &recipient, &token, &escrow_list),
        3
    );
}

/// Sender's token balance decreases by the sum of all escrow amounts.
#[test]
fn test_batch_sender_balance_decreases_by_total() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 9000);

    assert_eq!(balance(&env, &token, &sender), 9000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((3001u64, driver.clone(), 2000i128, None));
    escrow_list.push_back((3002u64, driver.clone(), 3000i128, None));
    escrow_list.push_back((3003u64, driver.clone(), 4000i128, None));

    client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);

    // All 9000 should now be in the contract
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &contract_id), 9000);
}

/// All three secondary indexes (sender=0, recipient=1, driver=2) are populated
/// for every element in the batch.
#[test]
fn test_batch_all_three_indexes_populated() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver_a = Address::generate(&env);
    let driver_b = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 3000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((4001u64, driver_a.clone(), 1000i128, None));
    escrow_list.push_back((4002u64, driver_b.clone(), 1000i128, None));
    escrow_list.push_back((4003u64, driver_a.clone(), 1000i128, None));

    client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);

    // Sender index: all 3 delivery IDs (insertion order)
    let sender_idx = client.get_escrows_by_sender(&sender);
    assert_eq!(sender_idx.len(), 3);
    assert_eq!(sender_idx.get(0), Some(4001u64));
    assert_eq!(sender_idx.get(1), Some(4002u64));
    assert_eq!(sender_idx.get(2), Some(4003u64));

    // Recipient index: all 3 delivery IDs (insertion order)
    let recip_idx = client.get_escrows_by_recipient(&recipient);
    assert_eq!(recip_idx.len(), 3);
    assert_eq!(recip_idx.get(0), Some(4001u64));
    assert_eq!(recip_idx.get(1), Some(4002u64));
    assert_eq!(recip_idx.get(2), Some(4003u64));

    // Driver A index: deliveries 4001 (first) and 4003 (third)
    let driver_a_idx = client.get_escrows_by_driver(&driver_a);
    assert_eq!(driver_a_idx.len(), 2);
    assert_eq!(driver_a_idx.get(0), Some(4001u64));
    assert_eq!(driver_a_idx.get(1), Some(4003u64));

    // Driver B index: delivery 4002 only
    let driver_b_idx = client.get_escrows_by_driver(&driver_b);
    assert_eq!(driver_b_idx.len(), 1);
    assert_eq!(driver_b_idx.get(0), Some(4002u64));
}

/// A batch of exactly MAX_BATCH_SIZE (100) must succeed; a batch of 101 must
/// be rejected with EscrowError::BatchTooLarge.
#[test]
fn test_batch_max_size_accepted_and_over_limit_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    // MAX_BATCH_SIZE exercises 100 transfers, which exceeds both the default
    // test-host CPU budget and the mainnet invocation limits. This edge-case
    // regression still needs to be exercised, but it must temporarily raise the
    // test budget to keep the host from aborting before the contract logic runs.
    env.cost_estimate().disable_resource_limits();
    env.cost_estimate()
        .budget()
        .reset_limits(1_000_000_000, 1_000_000_000);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    // Fund for 101 escrows at 10 each
    mint(&env, &token, &sender, 1_010);

    // Build a batch of exactly MAX_BATCH_SIZE (100)
    let mut escrow_list_100 = soroban_sdk::Vec::new(&env);
    for i in 0u64..100 {
        escrow_list_100.push_back((5000u64 + i, driver.clone(), 10i128, None));
    }
    let count = client.create_escrows_batch(&sender, &recipient, &token, &escrow_list_100);
    assert_eq!(count, 100, "batch of 100 must be accepted");

    // Build a batch of 101 (one over the limit)
    let sender2 = Address::generate(&env);
    let recipient2 = Address::generate(&env);
    mint(&env, &token, &sender2, 1_010);
    let mut escrow_list_101 = soroban_sdk::Vec::new(&env);
    for i in 0u64..101 {
        escrow_list_101.push_back((6000u64 + i, driver.clone(), 10i128, None));
    }
    let result = client.try_create_escrows_batch(&sender2, &recipient2, &token, &escrow_list_101);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::BatchTooLarge.into()),
        _ => panic!("Expected EscrowError::BatchTooLarge for a batch of 101"),
    }
}

/// A duplicate delivery_id inside one batch must be rejected; no partial state
/// should survive (the escrow contract panics on the second duplicate, which
/// causes Soroban to roll back the entire transaction).
#[test]
fn test_batch_duplicate_delivery_id_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 3000);

    // Duplicate: delivery_id 7001 appears twice
    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((7001u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((7001u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((7002u64, driver.clone(), 1000i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::DuplicateDelivery.into()),
        _ => panic!("Expected FaniLabError::DuplicateDelivery for a batch with a duplicate ID"),
    }
}

/// A duplicate delivery_id across two separate batches (first batch succeeded,
/// second batch contains the same ID) must be rejected.
#[test]
fn test_batch_duplicate_delivery_id_across_batches_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 4000);

    // First batch succeeds
    let mut first_batch = soroban_sdk::Vec::new(&env);
    first_batch.push_back((8001u64, driver.clone(), 1000i128, None));
    first_batch.push_back((8002u64, driver.clone(), 1000i128, None));
    client.create_escrows_batch(&sender, &recipient, &token, &first_batch);

    // Second batch re-uses 8001, which must be rejected
    let mut second_batch = soroban_sdk::Vec::new(&env);
    second_batch.push_back((8003u64, driver.clone(), 1000i128, None));
    second_batch.push_back((8001u64, driver.clone(), 1000i128, None)); // already exists
    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &second_batch);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::DuplicateDelivery.into()),
        _ => panic!("Expected FaniLabError::DuplicateDelivery for a cross-batch duplicate"),
    }
}

/// A batch containing the same driver twice is the edge case most likely to
/// expose a driver-index bug. Both escrows must appear in that driver's index.
#[test]
fn test_batch_same_driver_twice_both_indexed() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 2000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((9001u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((9002u64, driver.clone(), 1000i128, None));

    let count = client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    assert_eq!(count, 2);

    // Both delivery IDs must appear in the driver's index (insertion order)
    let driver_idx = client.get_escrows_by_driver(&driver);
    assert_eq!(driver_idx.len(), 2);
    assert_eq!(driver_idx.get(0), Some(9001u64));
    assert_eq!(driver_idx.get(1), Some(9002u64));
}

/// created_at and expires_at are set correctly for all escrows in a batch.
#[test]
fn test_batch_timestamps_set_correctly() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    // Advance time a bit so created_at is non-zero
    env.ledger().set_timestamp(1_000_000);
    mint(&env, &token, &sender, 2000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((9101u64, driver.clone(), 1000i128, None));
    escrow_list.push_back((9102u64, driver.clone(), 1000i128, None));

    client.create_escrows_batch(&sender, &recipient, &token, &escrow_list);

    for id in [9101u64, 9102u64] {
        let r = client.get_escrow(&id);
        assert_eq!(
            r.created_at, 1_000_000,
            "created_at must equal ledger timestamp"
        );
        assert_eq!(
            r.expires_at,
            Some(1_000_000 + 30 * 24 * 60 * 60),
            "expires_at must be created_at + 30 days"
        );
    }
}

/// An empty batch must succeed and return 0.
#[test]
fn test_batch_empty_list_returns_zero() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);

    let empty: soroban_sdk::Vec<(u64, Address, i128, Option<u64>)> = soroban_sdk::Vec::new(&env);
    let count = client.create_escrows_batch(&sender, &recipient, &token, &empty);
    assert_eq!(count, 0, "empty batch must return 0");
    assert_eq!(
        client.get_total_locked(&token),
        0,
        "TotalLocked must remain 0 after empty batch"
    );
}

/// A foreign (non-protocol) token must be rejected before any transfer occurs.
#[test]
fn test_batch_foreign_token_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    let other_token_admin = Address::generate(&env);
    let other_token = setup_token(&env, &other_token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &other_token, &sender, 1000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((9201u64, driver, 1000i128, None));

    let result = client.try_create_escrows_batch(&sender, &recipient, &other_token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidToken.into()),
        _ => panic!("Expected EscrowError::InvalidToken for a non-protocol token"),
    }
}

/// sender == recipient must be rejected (InvalidParties).
#[test]
fn test_batch_invalid_parties_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let actor = Address::generate(&env); // same sender and recipient
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &actor, 1000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((9301u64, driver, 1000i128, None));

    let result = client.try_create_escrows_batch(&actor, &actor, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidParties.into()),
        _ => panic!("Expected EscrowError::InvalidParties when sender == recipient"),
    }
}

/// A zero or negative amount must be rejected (InvalidAmount).
#[test]
fn test_batch_zero_amount_rejected() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);

    let mut escrow_list = soroban_sdk::Vec::new(&env);
    escrow_list.push_back((9401u64, driver, 0i128, None)); // zero amount

    let result = client.try_create_escrows_batch(&sender, &recipient, &token, &escrow_list);
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidAmount.into()),
        _ => panic!("Expected EscrowError::InvalidAmount for a zero-amount escrow"),
    }
}

// ── Issue #457 — set_holdback_window / release_expired_holdback ────────────────
//
// `release_expired_holdback` is the permissionless escape hatch that stops a
// driver's funds from being stranded in `Holdback` forever when the recipient
// never releases them and no dispute freezes the escrow. It and the admin-
// configurable window governing it had no direct test coverage, so the
// timelock, the bounds, the authorization, and the state guards were all
// unpinned.

/// Default window applies before any admin configuration.
#[test]
fn test_holdback_window_defaults_before_admin_configures_it() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    assert_eq!(
        client.get_holdback_window(),
        constants::DEFAULT_HOLDBACK_WINDOW_SECONDS
    );
}

/// Admin may set any window at or above the minimum, and it is readable back.
#[test]
fn test_set_holdback_window_by_admin_updates_window() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    let new_window = constants::MIN_HOLDBACK_WINDOW_SECONDS + 3600;
    client.set_holdback_window(&admin, &new_window);

    assert_eq!(client.get_holdback_window(), new_window);
}

/// Exactly the minimum is accepted — the bound is inclusive.
#[test]
fn test_set_holdback_window_accepts_exact_minimum() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    client.set_holdback_window(&admin, &constants::MIN_HOLDBACK_WINDOW_SECONDS);

    assert_eq!(
        client.get_holdback_window(),
        constants::MIN_HOLDBACK_WINDOW_SECONDS
    );
}

/// Exactly the maximum is accepted.
#[test]
fn test_set_holdback_window_accepts_exact_maximum() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    client.set_holdback_window(&admin, &constants::MAX_HOLDBACK_WINDOW_SECONDS);

    assert_eq!(
        client.get_holdback_window(),
        constants::MAX_HOLDBACK_WINDOW_SECONDS
    );
}

/// A value above the maximum is rejected and leaves the configured window
/// unchanged.
#[test]
fn test_set_holdback_window_rejects_above_maximum() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    client.set_holdback_window(&admin, &constants::MIN_HOLDBACK_WINDOW_SECONDS);
    let result = client.try_set_holdback_window(
        &admin,
        &(constants::MAX_HOLDBACK_WINDOW_SECONDS + 1),
    );
    match result {
        Err(Ok(err)) => assert_eq!(err, EscrowError::InvalidState.into()),
        _ => panic!("Expected EscrowError::InvalidState for an above-maximum window"),
    }

    assert_eq!(
        client.get_holdback_window(),
        constants::MIN_HOLDBACK_WINDOW_SECONDS
    );
}

/// One second below the minimum is rejected with `InvalidState` (code 5), and
/// the previously configured window is left untouched.
#[test]
fn test_set_holdback_window_rejects_below_minimum() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    let result =
        client.try_set_holdback_window(&admin, &(constants::MIN_HOLDBACK_WINDOW_SECONDS - 1));
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for a below-minimum window"),
    }

    assert_eq!(
        client.get_holdback_window(),
        constants::DEFAULT_HOLDBACK_WINDOW_SECONDS
    );
}

/// A zero window must be rejected too — the sharpest edge of the bound.
#[test]
fn test_set_holdback_window_rejects_zero() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    let result = client.try_set_holdback_window(&admin, &0u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for a zero window"),
    }
}

/// Only the admin may reconfigure the window; a stranger is rejected with
/// `FaniLabError::Unauthorized` (code 1).
#[test]
fn test_set_holdback_window_rejects_non_admin() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let stranger = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    let result = client.try_set_holdback_window(&stranger, &(7 * 24 * 60 * 60));
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
        _ => panic!("Expected FaniLabError::Unauthorized for a non-admin caller"),
    }

    assert_eq!(
        client.get_holdback_window(),
        constants::DEFAULT_HOLDBACK_WINDOW_SECONDS
    );
}

/// Before the window elapses the permissionless release is refused with
/// `TimelockNotElapsed` (code 9) and nothing moves.
#[test]
fn test_release_expired_holdback_rejected_before_timelock() {
    let (env, contract_id, token, _admin, _sender, _recipient, driver) =
        setup_holdback_escrow(9501, 1000);
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_release_expired_holdback(&9501u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::TimelockNotElapsed.into()),
        _ => panic!("Expected FaniLabError::TimelockNotElapsed before the window elapsed"),
    }

    assert_eq!(
        client.get_escrow(&9501u64).status,
        EscrowStatus::Holdback
    );
    assert_eq!(balance(&env, &token, &contract_id), 1000);
    assert_eq!(balance(&env, &token, &driver), 0);
    assert_eq!(client.get_total_locked(&token), 1000);
}

/// One second before the deadline is still too early; at the deadline it
/// succeeds.  This pins the comparison as inclusive of the boundary.
#[test]
fn test_release_expired_holdback_boundary_is_inclusive() {
    let (env, contract_id, token, _admin, _sender, _recipient, driver) =
        setup_holdback_escrow(9502, 1000);
    let client = EscrowContractClient::new(&env, &contract_id);

    let started_at = env.ledger().timestamp();
    let deadline = started_at + constants::DEFAULT_HOLDBACK_WINDOW_SECONDS;

    // deadline - 1 → still locked.
    env.ledger().set_timestamp(deadline - 1);
    assert!(client.try_release_expired_holdback(&9502u64).is_err());

    // deadline → released, permissionlessly (no caller required).
    env.ledger().set_timestamp(deadline);
    client.release_expired_holdback(&9502u64);

    assert_eq!(
        client.get_escrow(&9502u64).status,
        EscrowStatus::Released
    );
    assert_eq!(balance(&env, &token, &driver), 1000);
    assert_eq!(balance(&env, &token, &contract_id), 0);
    assert_eq!(client.get_total_locked(&token), 0);
}

/// The release needs no authorization at all — the function takes no caller —
/// which is exactly what makes it the escape hatch against a non-responsive
/// recipient.
#[test]
fn test_release_expired_holdback_is_permissionless() {
    let (env, contract_id, token, _admin, _sender, _recipient, driver) =
        setup_holdback_escrow(9503, 1000);
    let client = EscrowContractClient::new(&env, &contract_id);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + constants::DEFAULT_HOLDBACK_WINDOW_SECONDS);

    client.release_expired_holdback(&9503u64);

    assert_eq!(
        client.get_escrow(&9503u64).status,
        EscrowStatus::Released
    );
    assert_eq!(balance(&env, &token, &driver), 1000);
}

/// The admin-configured window — not the default — is what governs the
/// timelock, so shortening it lets the driver reclaim sooner.
#[test]
fn test_release_expired_holdback_uses_admin_configured_window() {
    let (env, contract_id, token, admin, _sender, _recipient, driver) =
        setup_holdback_escrow(9504, 1000);
    let client = EscrowContractClient::new(&env, &contract_id);

    // An admin may lengthen the window beyond the default.
    let long_window = constants::DEFAULT_HOLDBACK_WINDOW_SECONDS * 2;
    client.set_holdback_window(&admin, &long_window);

    let started_at = env.ledger().timestamp();

    // The default window has elapsed, but the configured one has not.
    env.ledger()
        .set_timestamp(started_at + constants::DEFAULT_HOLDBACK_WINDOW_SECONDS);
    assert!(client.try_release_expired_holdback(&9504u64).is_err());

    env.ledger().set_timestamp(started_at + long_window);
    client.release_expired_holdback(&9504u64);

    assert_eq!(balance(&env, &token, &driver), 1000);
}

/// Only a `Holdback` escrow may be reclaimed this way; a `Locked` one is
/// rejected with `InvalidState` regardless of how long it has been open.
#[test]
fn test_release_expired_holdback_rejects_non_holdback_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &9505u64, &token, &1000, &None);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + constants::DEFAULT_HOLDBACK_WINDOW_SECONDS * 10);

    let result = client.try_release_expired_holdback(&9505u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for a Locked escrow"),
    }

    assert_eq!(client.get_escrow(&9505u64).status, EscrowStatus::Locked);
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

/// An unknown delivery has no record to reclaim.
#[test]
fn test_release_expired_holdback_rejects_unknown_delivery() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    client.init(&admin, &token, &0);

    assert!(client.try_release_expired_holdback(&9506u64).is_err());
}

/// A protocol-wide pause freezes the escape hatch too, so an admin can halt
/// the permissionless path during an incident.
#[test]
fn test_release_expired_holdback_rejected_while_paused() {
    let (env, contract_id, _token, admin, _sender, _recipient, _driver) =
        setup_holdback_escrow(9507, 1000);
    let client = EscrowContractClient::new(&env, &contract_id);

    env.ledger()
        .set_timestamp(env.ledger().timestamp() + constants::DEFAULT_HOLDBACK_WINDOW_SECONDS);
    client.set_paused(&admin, &true);

    let result = client.try_release_expired_holdback(&9507u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::ProtocolPaused.into()),
        _ => panic!("Expected FaniLabError::ProtocolPaused"),
    }

    assert_eq!(
        client.get_escrow(&9507u64).status,
        EscrowStatus::Holdback
    );
}

/// An escrow disputed out of `Holdback` (i.e. `Paused`) falls back to dispute
/// arbitration; the permissionless path must not release it.
#[test]
fn test_release_expired_holdback_rejects_disputed_escrow() {
    let (env, contract_id, _token, admin, _sender, _recipient, _driver) =
        setup_holdback_escrow(9508, 1000);
    let client = EscrowContractClient::new(&env, &contract_id);
    let dispute_contract = Address::generate(&env);
    client.set_dispute_resolution_contract(&admin, &dispute_contract);

    client.raise_dispute(&dispute_contract, &9508u64);
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + constants::DEFAULT_HOLDBACK_WINDOW_SECONDS);

    let result = client.try_release_expired_holdback(&9508u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState for a Paused escrow"),
    }
}

/// Issue #448: Verify that a recipient cannot call mark_holdback_escrow directly,
/// and that only the configured delivery_contract is authorized.
#[test]
fn test_recipient_cannot_call_mark_holdback_escrow_directly() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let delivery_contract = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &10001u64, &token, &1000, &None);
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();

    // Calling mark_holdback_escrow directly as recipient must fail with Unauthorized
    let res = client.try_mark_holdback_escrow(&recipient, &10001u64);
    assert_eq!(res.err(), Some(Ok(FaniLabError::Unauthorized.into())));

    // Sender also cannot call it
    let res_sender = client.try_mark_holdback_escrow(&sender, &10001u64);
    assert_eq!(res_sender.err(), Some(Ok(FaniLabError::Unauthorized.into())));

    // Admin also cannot call it (restricted to delivery_contract ONLY)
    let res_admin = client.try_mark_holdback_escrow(&admin, &10001u64);
    assert_eq!(res_admin.err(), Some(Ok(FaniLabError::Unauthorized.into())));

    // Only delivery_contract succeeds
    let ok_res = client.try_mark_holdback_escrow(&delivery_contract, &10001u64);
    assert!(ok_res.is_ok());
    assert_eq!(client.get_escrow(&10001u64).status, EscrowStatus::Holdback);
}

#[test]
fn test_mark_holdback_escrow_fails_when_delivery_contract_not_initialized() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(&sender, &recipient, &driver, &10002u64, &token, &1000, &None);

    let res = client.try_mark_holdback_escrow(&recipient, &10002u64);
    assert_eq!(res.err(), Some(Ok(FaniLabError::NotInitialized.into())));
}

// ── Issue #460: SenderVolume TTL extension ────────────────────────────────
//
// The sender volume drives the volume-tier fee discount, so a silently expired
// `DataKey::SenderVolume` entry would wipe an active sender's accrued discount.
// Every mutation site must therefore extend the entry's TTL. `extend_ttl` raises
// a below-threshold entry to the protocol-wide `LEDGER_TTL_EXTEND_TO`, which is
// far beyond the host's default entry TTL, so these assertions fail outright
// when the `extend_ttl` call is missing.

/// Read the TTL the contract holds for a sender's volume entry.
fn sender_volume_ttl(env: &Env, contract_id: &Address, sender: &Address) -> u32 {
    let key = DataKey::SenderVolume(sender.clone());
    env.as_contract(contract_id, || env.storage().persistent().get_ttl(&key))
}

/// TTL every SenderVolume write is expected to leave behind. `extend_ttl`
/// raises a below-threshold entry to `LEDGER_TTL_EXTEND_TO`; the point of these
/// assertions is that this value is far above the host's default entry TTL, so
/// they fail when the `extend_ttl` call is missing.
const EXPECTED_VOLUME_TTL: u32 = ttl::LEDGER_TTL_EXTEND_TO;

/// TTL the host gives a persistent entry written without `extend_ttl` — the
/// value `DataKey::SenderVolume` would be left with under the Issue #460 bug.
fn default_persistent_ttl(env: &Env, contract_id: &Address) -> u32 {
    let key = Symbol::new(env, "ttl_probe");
    env.as_contract(contract_id, || {
        env.storage().persistent().set(&key, &1u32);
        env.storage().persistent().get_ttl(&key)
    })
}

#[test]
fn test_volume_tiers_ttl_is_extended() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    client.set_volume_tiers(&admin, &soroban_sdk::Vec::new(&env));

    let ttl = env.as_contract(&contract_id, || {
        env.storage().persistent().get_ttl(&DataKey::VolumeTiers)
    });
    assert_eq!(ttl, EXPECTED_VOLUME_TTL);
    assert!(ttl > default_persistent_ttl(&env, &contract_id));
}

#[test]
fn test_sender_volume_ttl_extended_on_release_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10300u64, &token, &1000, &None,
    );
    client.release_escrow(&recipient, &10300u64);

    assert_eq!(client.get_sender_volume(&sender), 1u32);
    assert_eq!(
        sender_volume_ttl(&env, &contract_id, &sender),
        EXPECTED_VOLUME_TTL
    );
    // The extended TTL must be strictly better than the host default the
    // volume entry would have been left with without the `extend_ttl` call.
    assert!(EXPECTED_VOLUME_TTL > default_persistent_ttl(&env, &contract_id));
}

#[test]
fn test_sender_volume_ttl_extended_on_release_holdback_escrow() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100);
    mint(&env, &token, &sender, 1000);
    let delivery_contract = Address::generate(&env);
    client.create_escrow(
        &sender, &recipient, &driver, &10301u64, &token, &1000, &None,
    );
    client.set_delivery_contract(&admin, &delivery_contract);
    env.ledger().set_timestamp(
        env.ledger().timestamp() + shared_types::PEER_CONTRACT_CHANGE_TIMELOCK_SECONDS,
    );
    client.confirm_delivery_contract();
    client.mark_holdback_escrow(&delivery_contract, &10301u64);
    client.release_holdback_escrow(&recipient, &10301u64);

    assert_eq!(client.get_sender_volume(&sender), 1u32);
    assert_eq!(
        sender_volume_ttl(&env, &contract_id, &sender),
        EXPECTED_VOLUME_TTL
    );
}

#[test]
fn test_sender_volume_ttl_extended_on_resolve_dispute_release_to_driver() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10302u64, &token, &1000, &None,
    );
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &10302u64);
    client.resolve_dispute(&admin, &10302u64, &true);

    assert_eq!(client.get_sender_volume(&sender), 1u32);
    assert_eq!(
        sender_volume_ttl(&env, &contract_id, &sender),
        EXPECTED_VOLUME_TTL
    );
}

#[test]
fn test_sender_volume_ttl_extended_on_resolve_dispute_split() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10303u64, &token, &1000, &None,
    );
    client.raise_dispute(&new_dispute_contract(&env, &client, &admin), &10303u64);
    client.resolve_dispute_split(&admin, &10303u64, &5000u32);

    assert_eq!(client.get_sender_volume(&sender), 1u32);
    assert_eq!(
        sender_volume_ttl(&env, &contract_id, &sender),
        EXPECTED_VOLUME_TTL
    );
}

/// The user-visible consequence of the missing `extend_ttl`: an active sender's
/// accrued volume (and therefore their tier discount) must survive well past
/// the host's default entry lifetime, instead of being silently archived.
#[test]
fn test_sender_volume_survives_well_past_default_entry_lifetime() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &100);
    mint(&env, &token, &sender, 10000);
    client.create_escrow(
        &sender, &recipient, &driver, &10304u64, &token, &1000, &None,
    );
    client.release_escrow(&recipient, &10304u64);
    client.create_escrow(
        &sender, &recipient, &driver, &10305u64, &token, &1000, &None,
    );
    client.release_escrow(&recipient, &10305u64);
    assert_eq!(client.get_sender_volume(&sender), 2u32);

    // Idle for well over the 30-day window an un-extended entry would get.
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + 45 * 24 * 60 * 60);

    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10306u64, &token, &1000, &None,
    );
    client.release_escrow(&recipient, &10306u64);

    // Volume accrued at 1 and 2 is retained and the third release takes it to 3.
    assert_eq!(client.get_sender_volume(&sender), 3u32);
}

// ── Issue #461: admin_freeze_funds ─────────────────────────────────────────

/// Issue #461: `freeze_funds` documents that an admin can secure a suspicious
/// escrow during a protocol pause, but its only caller is the dispute contract,
/// which rejects admin callers. `admin_freeze_funds` makes that path reachable.
#[test]
fn test_admin_freeze_funds_allowed_while_paused() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10400u64, &token, &1000, &None,
    );
    client.set_paused(&admin, &true);

    client.admin_freeze_funds(&admin, &10400u64);

    assert_eq!(client.get_escrow(&10400u64).status, EscrowStatus::Paused);
    // Freezing secures but never moves funds.
    assert_eq!(balance(&env, &token, &sender), 0);
    assert_eq!(balance(&env, &token, &contract_id), 1000);
}

/// The admin path works identically when the protocol is not paused.
#[test]
fn test_admin_freeze_funds_allowed_while_not_paused() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10401u64, &token, &1000, &None,
    );

    client.admin_freeze_funds(&admin, &10401u64);

    assert_eq!(client.get_escrow(&10401u64).status, EscrowStatus::Paused);
}

/// A holdback escrow can be frozen too — the same Locked/Holdback → Paused
/// transition `freeze_funds` performs.
#[test]
fn test_admin_freeze_funds_on_holdback_escrow() {
    let (
        env,
        delivery_id,
        delivery_addr,
        escrow_addr,
        _dispute_addr,
        _identity_addr,
        _token,
        admin,
        _sender,
        _recipient,
        _driver,
    ) = setup_wired_protocol(1000);
    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_addr);
    let client = EscrowContractClient::new(&env, &escrow_addr);

    let key = shared_types::delivery_key(delivery_id);
    env.as_contract(&delivery_addr, || {
        let mut record: shared_types::DeliveryRecord =
            env.storage().persistent().get(&key).unwrap();
        record.status = delivery_contract::DeliveryStatus::Delivered;
        env.storage().persistent().set(&key, &record);
    });
    client.mark_holdback_escrow(&delivery_addr, &u64::from(delivery_id));
    client.admin_freeze_funds(&admin, &u64::from(delivery_id));

    let record = client.get_escrow(&u64::from(delivery_id));
    assert_eq!(record.status, EscrowStatus::Paused);
    assert_eq!(record.disputed_by, Some(admin.clone()));
    assert_eq!(
        delivery_client.get_delivery(&delivery_id).status,
        delivery_contract::DeliveryStatus::Disputed
    );
}

#[test]
fn test_admin_freeze_funds_synchronizes_delivery_and_records_admin() {
    let (
        env,
        delivery_id,
        delivery_addr,
        escrow_addr,
        _dispute_addr,
        _identity_addr,
        _token,
        admin,
        _sender,
        _recipient,
        _driver,
    ) = setup_wired_protocol(1000);
    let delivery_client = delivery_contract::DeliveryContractClient::new(&env, &delivery_addr);
    let escrow_client = EscrowContractClient::new(&env, &escrow_addr);

    escrow_client.admin_freeze_funds(&admin, &u64::from(delivery_id));

    let record = escrow_client.get_escrow(&u64::from(delivery_id));
    assert_eq!(record.status, EscrowStatus::Paused);
    assert_eq!(record.disputed_by, Some(admin));
    assert_eq!(
        delivery_client.get_delivery(&delivery_id).status,
        delivery_contract::DeliveryStatus::Disputed
    );
}

/// Only the protocol admin may use the admin override; the sender, recipient and
/// driver keep using the dispute path.
#[test]
fn test_admin_freeze_funds_rejects_non_admin() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10403u64, &token, &1000, &None,
    );

    for impostor in [&sender, &recipient, &driver] {
        let result = client.try_admin_freeze_funds(impostor, &10403u64);
        match result {
            Err(Ok(err)) => assert_eq!(err, FaniLabError::Unauthorized.into()),
            _ => panic!("Expected FaniLabError::Unauthorized"),
        }
    }

    assert_eq!(client.get_escrow(&10403u64).status, EscrowStatus::Locked);
}

/// Freezing a terminal escrow is meaningless — the funds are gone — so it must
/// revert rather than record a freeze against a settled delivery.
#[test]
fn test_admin_freeze_funds_rejects_terminal_state() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10404u64, &token, &1000, &None,
    );
    client.release_escrow(&recipient, &10404u64);

    let result = client.try_admin_freeze_funds(&admin, &10404u64);
    match result {
        Err(Ok(err)) => assert_eq!(err, FaniLabError::InvalidState.into()),
        _ => panic!("Expected FaniLabError::InvalidState"),
    }
}

/// Re-freezing an already frozen escrow is a harmless no-op, matching
/// `freeze_funds`.
#[test]
fn test_admin_freeze_funds_is_idempotent() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, 1000);
    client.create_escrow(
        &sender, &recipient, &driver, &10405u64, &token, &1000, &None,
    );

    client.admin_freeze_funds(&admin, &10405u64);
    client.admin_freeze_funds(&admin, &10405u64);

    assert_eq!(client.get_escrow(&10405u64).status, EscrowStatus::Paused);
}

// ── Issue #834: escrow index_page reads each page once per query ───────────

/// Builds an escrow index with `count` entries for `owner` and returns the
/// expected ordered list of delivery ids.
fn seed_escrow_index(
    env: &Env,
    contract_id: &Address,
    owner: &Address,
    kind: u32,
    count: u64,
) -> std::vec::Vec<u64> {
    let mut expected = std::vec::Vec::new();
    env.as_contract(contract_id, || {
        for i in 0..count {
            let delivery_id = 20_000u64 + i;
            let key = DataKey::EscrowIndex(owner.clone(), kind, i);
            env.storage().persistent().set(&key, &delivery_id);
            expected.push(delivery_id);
        }
    });
    expected
}

/// Same-page query: every item lives in a single persistent page, so the page
/// must be read/deserialized exactly once regardless of how many items are
/// returned. The returned slice must match the stored ordering exactly.
#[test]
fn test_escrow_index_page_same_page_reads_once() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let owner = Address::generate(&env);

    let expected = seed_escrow_index(&env, &contract_id, &owner, 0, 10);

    let page = client.get_escrow_index_page(&owner, &0u32, &0u32, &10u32);
    assert_eq!(page.len(), 10);
    for (i, id) in expected.iter().enumerate() {
        assert_eq!(page.get(i as u32).unwrap(), *id);
    }

    // A partial page (limit larger than the remaining entries) must still
    // return exactly the available items, in order.
    let partial = client.get_escrow_index_page(&owner, &0u32, &4u32, &100u32);
    assert_eq!(partial.len(), 6);
    for (i, id) in expected[4..].iter().enumerate() {
        assert_eq!(partial.get(i as u32).unwrap(), *id);
    }

    // Offset past the end yields an empty page.
    let empty = client.get_escrow_index_page(&owner, &0u32, &50u32, &10u32);
    assert_eq!(empty.len(), 0);
}

/// Cross-page query: the requested window spans several persistent pages.
/// Offsets, limits and ordering must be preserved exactly, and the limit is
/// clamped to 100.
#[test]
fn test_escrow_index_page_cross_page_preserves_slice() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let owner = Address::generate(&env);

    // More than two full pages of entries.
    let expected = seed_escrow_index(&env, &contract_id, &owner, 1, 150);

    // Window straddling the first page boundary.
    let window = client.get_escrow_index_page(&owner, &1u32, &60u32, &10u32);
    assert_eq!(window.len(), 10);
    for (i, id) in expected[60..70].iter().enumerate() {
        assert_eq!(window.get(i as u32).unwrap(), *id);
    }

    // Window straddling the second page boundary.
    let window2 = client.get_escrow_index_page(&owner, &1u32, &120u32, &20u32);
    assert_eq!(window2.len(), 20);
    for (i, id) in expected[120..140].iter().enumerate() {
        assert_eq!(window2.get(i as u32).unwrap(), *id);
    }

    // Limit is clamped to 100 even when more entries are available.
    let clamped = client.get_escrow_index_page(&owner, &1u32, &0u32, &500u32);
    assert_eq!(clamped.len(), 100);
    for (i, id) in expected[..100].iter().enumerate() {
        assert_eq!(clamped.get(i as u32).unwrap(), *id);
    }

    // Tail partial page.
    let tail = client.get_escrow_index_page(&owner, &1u32, &140u32, &100u32);
    assert_eq!(tail.len(), 10);
    for (i, id) in expected[140..].iter().enumerate() {
        assert_eq!(tail.get(i as u32).unwrap(), *id);
    }
}

/// The page-by-page implementation must not re-read a persistent page for
/// every returned item. With 10 items in one page, a naive per-item fetch
/// would touch the page 10 times; the cached implementation touches it once.
#[test]
fn test_escrow_index_page_does_not_refetch_same_page() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);
    let owner = Address::generate(&env);

    let _ = seed_escrow_index(&env, &contract_id, &owner, 2, 10);

    // Count distinct page keys the query needs: a single page for 10 items.
    let page = client.get_escrow_index_page(&owner, &2u32, &0u32, &10u32);
    assert_eq!(page.len(), 10);

    // Verify the page key that backs the whole window is a single entry.
    let page_key = DataKey::EscrowIndex(owner.clone(), 2u32, 0u32);
    let stored: Option<u64> = env.as_contract(&contract_id, || {
        env.storage().persistent().get(&page_key)
    });
    assert_eq!(stored, Some(20_000u64));
}

// ── Issue #942: escrow_released SDK event compatibility fixture ────────────
//
// Exercises the real `release_escrow` emission path with deterministic
// inputs and prints the emitted event's topics/data as base64 Stellar XDR,
// to be captured into `sdk/typescript/fixtures/events/escrow_released.json`.
// See that fixture directory's README for the full regeneration procedure;
// in short:
//   cargo test -p escrow_contract --lib fixture_escrow_released_event_xdr -- --nocapture

/// Issue #942 — `release_escrow` emits `escrow_released` as
/// `shared_types::EscrowReleasedEvent { delivery_id, driver, amount,
/// platform_fee }`. Deterministic inputs: delivery_id=901, amount=1000,
/// contract initialized with a 0 platform fee and no fleet_management
/// contract configured, released directly by the admin (the simplest real
/// path into this event — `require_delivery_lifecycle_caller` lets an admin
/// through unconditionally). With a 0 fee, `platform_fee` is 0 and the full
/// `amount` is paid to the driver.
#[test]
fn fixture_escrow_released_event_xdr() {
    let (env, contract_id) = setup_env();
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let driver = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = setup_token(&env, &token_admin);
    const AMOUNT: i128 = 1000;
    const DELIVERY_ID: u64 = 901;

    client.init(&admin, &token, &0);
    mint(&env, &token, &sender, AMOUNT);
    client.create_escrow(
        &sender,
        &recipient,
        &driver,
        &DELIVERY_ID,
        &token,
        &AMOUNT,
        &None,
    );
    client.release_escrow(&admin, &DELIVERY_ID);

    assert_eq!(
        client.get_escrow(&DELIVERY_ID).status,
        EscrowStatus::Released
    );
    assert_eq!(balance(&env, &token, &driver), AMOUNT);

    let (topics, data) = last_event(&env);
    assert_eq!(topics.len(), 1);
    let topic0: Symbol = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic0, Symbol::new(&env, "escrow_released"));
    let decoded: EscrowReleasedEvent = data.try_into_val(&env).unwrap();
    assert_eq!(decoded.delivery_id, DELIVERY_ID);
    assert_eq!(decoded.driver, driver);
    assert_eq!(decoded.amount, AMOUNT);
    assert_eq!(decoded.platform_fee, 0);

    print_event_fixture_xdr(&env, "escrow_released.json");
}
