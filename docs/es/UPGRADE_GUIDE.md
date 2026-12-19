# Contract Upgrade Guide

This guide explains how to safely upgrade Soroban smart contracts on the Stellar network, covering planning, execution, state migration, rollback procedures, and emergency response.

## Overview

Contract upgrades allow you to fix bugs, add features, and improve performance without losing contract state or address. Soroban contracts are upgradeable by design: a contract can replace its own WASM bytecode while preserving its storage, balance, and contract ID.

Key principles:

- **Upgrades are explicit**: a contract must implement an upgrade entry point that calls `update_current_contract_wasm`.
- **State is preserved**: storage entries remain intact unless your migration logic modifies them.
- **Upgrades are irreversible on-chain**: once the new WASM is installed, the old code is gone. Rollback requires deploying the previous WASM again.
- **Plan for failure**: every upgrade should have a tested rollback path and a communication plan.

> **Note**: This guide assumes you are familiar with Soroban contract development. For general migration topics, see the [Migration Guide](../MIGRATION_GUIDE.md).

## Pre-Upgrade Checklist

Before upgrading a contract in production, verify each item:

- [ ] **Audit the new WASM**: the new code has been reviewed and audited, and its hash matches the artifact you intend to deploy.
- [ ] **Test on testnet**: the upgrade has been executed end-to-end on testnet with realistic state.
- [ ] **Verify storage compatibility**: new code reads existing storage keys correctly and does not silently corrupt data.
- [ ] **Prepare migration logic**: if storage layout changes, a migration function is implemented and tested.
- [ ] **Confirm admin authorization**: the account or multisig authorized to perform the upgrade is available and has the required signatures.
- [ ] **Record the current WASM hash**: store the hash of the currently deployed WASM so you can roll back.
- [ ] **Prepare rollback plan**: the previous WASM artifact is archived and accessible.
- [ ] **Notify stakeholders**: users, integrators, and indexers have been informed of the upgrade window.
- [ ] **Monitor after upgrade**: dashboards and alerts are in place to detect failures.

## Upgrade Types

### In-Place Upgrade

The contract replaces its own WASM bytecode via an entry point. Storage is untouched. This is the most common upgrade type and is suitable when the storage layout is unchanged or backward compatible.

```rust
pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
    let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
    admin.require_auth();
    env.deployer().update_current_contract_wasm(new_wasm_hash);
}
```

### Upgrade with State Migration

The contract upgrades its WASM and then runs a migration function to transform existing storage into the new layout. Migration should be idempotent and guarded so it runs only once.

```rust
pub fn upgrade_and_migrate(env: Env, new_wasm_hash: BytesN<32>) {
    let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
    admin.require_auth();
    env.deployer().update_current_contract_wasm(new_wasm_hash);
    migrate(&env);
}

fn migrate(env: &Env) {
    if env.storage().instance().has(&DataKey::MigratedV2) {
        return;
    }
    // Transform storage here.
    env.storage().instance().set(&DataKey::MigratedV2, &true);
}
```

### Redeployment

A new contract is deployed at a new address and state is copied over. This breaks the contract ID and requires integrators to update their configuration. Use only when in-place upgrade is impossible.

## Upgrade Process

1. **Build and hash the new WASM**

   ```bash
   stellar contract build
   sha256sum target/wasm32-unknown-unknown/release/my_contract.wasm
   ```

2. **Install the WASM on-chain**

   ```bash
   stellar contract install \
     --wasm target/wasm32-unknown-unknown/release/my_contract.wasm \
     --source <ADMIN_SECRET_KEY> \
     --network testnet
   ```

   This returns a WASM hash. Record it.

3. **Invoke the upgrade entry point**

   ```bash
   stellar contract invoke \
     --id <CONTRACT_ID> \
     --source <ADMIN_SECRET_KEY> \
     --network testnet \
     -- upgrade \
     --new_wasm_hash <WASM_HASH>
   ```

4. **Verify the upgrade**

   Confirm the contract responds correctly to read calls and that storage values are as expected.

5. **Run migration (if applicable)**

   If migration is separate from the upgrade entry point, invoke it immediately after the upgrade and verify the results.

## State Migration

State migration transforms existing storage into a layout compatible with the new code. Follow these guidelines:

- **Keep migrations idempotent**: running the migration twice must not corrupt state.
- **Guard with a flag**: store a migration marker in instance storage and check it before migrating.
- **Migrate in batches**: for large state, migrate entries in bounded batches to avoid exceeding resource limits.
- **Preserve keys where possible**: reusing existing keys reduces migration complexity.
- **Never delete data without a backup**: if you must remove entries, archive them first.

Example of a batched migration:

```rust
pub fn migrate_batch(env: Env, start: u32, limit: u32) {
    let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
    admin.require_auth();
    let end = start.saturating_add(limit);
    for i in start..end {
        if let Some(old) = env.storage().persistent().get::<_, OldRecord>(&DataKey::Old(i)) {
            let new = convert(old);
            env.storage().persistent().set(&DataKey::New(i), &new);
            env.storage().persistent().remove(&DataKey::Old(i));
        }
    }
}
```

## Rollback Procedure

Because on-chain upgrades are irreversible, rollback means installing the previous WASM and invoking the upgrade entry point again.

1. **Retrieve the previous WASM hash** from your records or from the deployment history.
2. **Install the previous WASM** if it is no longer available on-chain:

   ```bash
   stellar contract install \
     --wasm path/to/previous_contract.wasm \
     --source <ADMIN_SECRET_KEY> \
     --network testnet
   ```

3. **Invoke the upgrade entry point** with the previous WASM hash:

   ```bash
   stellar contract invoke \
     --id <CONTRACT_ID> \
     --source <ADMIN_SECRET_KEY> \
     --network testnet \
     -- upgrade \
     --new_wasm_hash <PREVIOUS_WASM_HASH>
   ```

4. **Revert state changes** if the migration modified storage. This requires a reverse migration function that was tested before the upgrade.

> **Warning**: Rollback does not automatically undo storage changes. If your upgrade migrated state, you must provide and test a reverse migration.

## Version Compatibility

- **Storage schema versioning**: store a schema version in instance storage and check it on every entry point that reads storage.
- **Backward compatibility**: new code should tolerate old storage layouts during the migration window.
- **Forward compatibility**: old code should not be expected to read new storage layouts after an upgrade.
- **Interface stability**: changing public function signatures breaks integrators. Treat interface changes as breaking changes and coordinate them.

Example version check:

```rust
const SCHEMA_VERSION: u32 = 2;

fn check_version(env: &Env) {
    let version: u32 = env
        .storage()
        .instance()
        .get(&DataKey::SchemaVersion)
        .unwrap_or(1);
    assert!(version <= SCHEMA_VERSION, "unsupported schema version");
}
```

## Testing Upgrades

Test every upgrade path before deploying to mainnet:

- **Unit tests**: test migration functions with representative old state.
- **Integration tests**: simulate the full upgrade sequence on a local network.
- **Idempotency tests**: run migrations twice and assert state is unchanged the second time.
- **Rollback tests**: perform an upgrade, then roll back, and verify state is consistent.
- **Resource tests**: measure CPU and memory usage of migration batches to stay within limits.

Example test using the Soroban SDK test utilities:

```rust
#[test]
fn test_upgrade_preserves_state() {
    let env = Env::default();
    env.mock_all_auths();
    // Deploy v1, write state, upgrade to v2, assert state is preserved.
}
```

## Communication Plan

Communicate upgrades clearly and early:

- **Advance notice**: announce the upgrade window at least 48 hours in advance for non-emergency upgrades.
- **Channels**: use your project's official channels (status page, Discord, Telegram, mailing list).
- **Content**: include the upgrade time, expected downtime (if any), affected contracts, and what integrators must do.
- **Post-upgrade confirmation**: confirm completion and summarize any changes.
- **Incident channel**: provide a way for integrators to report issues during and after the upgrade.

## Emergency Upgrades

Emergency upgrades address critical vulnerabilities or outages. They follow the same technical process but compress the timeline.

- **Pre-authorized path**: maintain a documented, pre-approved procedure and authorized signers so you can act quickly.
- **Minimal change**: ship the smallest fix possible. Do not bundle unrelated changes.
- **Skip non-essential steps only**: you may shorten the notice period, but never skip testing the fix or verifying the WASM hash.
- **Post-mortem**: after the emergency is resolved, document the incident, the fix, and any process improvements.
- **Retroactive communication**: notify stakeholders as soon as the immediate risk is contained.

> **Warning**: Emergency upgrades are high-risk. A rushed upgrade that corrupts state is worse than a brief outage. Verify the fix on testnet whenever time permits.