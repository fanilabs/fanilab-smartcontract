# Testing

This document describes how the test suites are organized and how to run them.

## Running tests

### TypeScript SDK

```bash
cd sdk/typescript
npm test
```

### Contracts

```bash
cargo test
```

## SDK encoder parity tests

The TypeScript SDK includes parity tests under `sdk/typescript/src/__tests__` that
validate the SDK encoders against the compiled contract specifications.

### What is validated

For every exposed contract method, the parity tests compare the SDK encoder
output against the contract spec extracted from the compiled WASM binaries:

- **Argument count** — the number of arguments the SDK encoder produces must
  match the number of parameters declared in the contract spec.
- **Argument order** — arguments must be encoded in the same order as declared
  in the contract spec.
- **ScVal types** — each encoded argument must use the ScVal type declared for
  the corresponding parameter in the contract spec.

### Extracting contract specs from WASM

Soroban contract specs are embedded in the compiled WASM binaries as custom
sections. The parity tests parse these spec entries directly from the WASM
artifacts so that the SDK encoders are checked against the actual compiled
contract interface rather than a hand-maintained copy.

To regenerate the WASM artifacts used by the parity tests, build the contracts:

```bash
cargo build --target wasm32-unknown-unknown --release
```

The resulting `.wasm` files are consumed by the parity tests to extract the
contract spec entries.

### Adding coverage for a new method

When a new method is exposed by a contract, the parity test will automatically
pick it up from the extracted contract spec. If the SDK encoder for that method
does not match the spec (argument count, order, or ScVal types), the test will
fail with a message identifying the mismatched method and argument.

## Testing authorization without blanket `mock_all_auths()`

Calling `env.mock_all_auths()` (or `env.mock_all_auths_allowing_non_root_auth()`)
automatically approves **every** `require_auth()` and `require_auth_for_args()`
check in a test. While convenient during fixture setup, relying on blanket mocks
for authorization-sensitive tests can hide critical security regressions:

- A missing `require_auth()` call will never fail a test.
- Passing the wrong caller address (e.g., checking `admin` instead of `buyer`
  or `carrier`) will still succeed silently.
- Unexpected nested cross-contract authorizations (`sub_invokes`) go unchecked.

### 1. Prefer targeted `env.mock_auths(...)` for security-critical paths

Grant authorization explicitly for the exact caller, contract, function name,
and arguments expected by the entrypoint:

```rust
use soroban_sdk::{
    testutils::{Address as _, MockAuth, MockAuthInvoke},
    Address, Env, IntoVal,
};

#[test]
fn test_admin_only_entrypoint_with_targeted_auth() {
    let env = Env::default();
    let contract_id = env.register(MyContract, ());
    let client = MyContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    // Authorize only `admin` invoking `set_config` with the exact arguments.
    client
        .mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_config",
                args: (admin.clone(), 100u32).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_config(&admin, &100u32);
}
```

### 2. Assert recorded authorizations with `env.auths()`

When a test uses `env.mock_all_auths()` for multi-step setup, assert the exact
authorization tree recorded on the target call via `env.auths()`:

```rust
use soroban_sdk::{
    testutils::{AuthorizedFunction, AuthorizedInvocation},
    Symbol,
};

let auths = env.auths();
assert_eq!(auths.len(), 1);
let (authorized_addr, invocation) = &auths[0];
assert_eq!(authorized_addr, &expected_caller);
assert_eq!(
    invocation.function,
    AuthorizedFunction::Contract((
        contract_id.clone(),
        Symbol::new(&env, "release_funds"),
        expected_args,
    ))
);
```

### 3. Write negative tests without any auth mocks

To prove an entrypoint actually enforces authorization, invoke it in a clean
`Env::default()` **without** calling `mock_all_auths()` (or mock only a
non-privileged account) and assert that the call fails:

```rust
#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn test_unauthorized_caller_is_rejected() {
    let env = Env::default();
    let contract_id = env.register(MyContract, ());
    let client = MyContractClient::new(&env, &contract_id);
    let attacker = Address::generate(&env);

    // No `mock_all_auths()` here: missing or invalid auth must trap.
    client.restricted_action(&attacker);
}
```

### Guidelines for contributors

- **New authorization-sensitive entrypoints** must include at least one negative
  test without `mock_all_auths()` and one test verifying the exact signer via
  `mock_auths(...)` or `env.auths()`.
- **Cross-contract calls** should enumerate expected `sub_invokes` explicitly
  rather than falling back to `mock_all_auths_allowing_non_root_auth()` in the
  assertion phase.
- **Fixture setup helpers** may use `mock_all_auths()` only to initialize
  unrelated state, provided the test resets or scopes authorizations before
  exercising the behavior under test.

## End-to-end testing on a local network

The in-process `Env` fixtures used by the contract tests are fast and
deterministic, but they do not exercise RPC, transaction submission, or the
deployed application configuration. For end-to-end testing, run the contracts
against a local Stellar network instead of a public testnet.

The local-network walkthrough in [DEPLOYMENT.md](./DEPLOYMENT.md) covers the
full setup:

- **Prerequisites** — the exact tool versions and local network environment
  required.
- **Local RPC and network configuration** — starting a local RPC endpoint and
  pointing the SDK and scripts at it.
- **Token and account setup** — creating funded test identities and a test
  token.
- **Deployment** — deploying and initializing the contracts against the local
  network, plus a minimal verified invocation.
- **Teardown and state reset** — resetting local state without touching public
  network manifests.

Use the in-process `Env` fixtures for unit and contract-level tests, and the
local-network walkthrough when you need to verify RPC, deployment, and
application configuration end to end.

