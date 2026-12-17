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
