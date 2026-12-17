# Deployment

This document describes how to deploy the project and how the initialization
scripts resolve their configuration.

## Configuration files

The initialization scripts (`scripts/initialize-contract.sh` and any companion
initialization script) load environment configuration from a `.env` file. By
default they use the repository `.env` located at the repository root.

### Supplying an external configuration file

You can point the scripts at an externally supplied configuration file instead
of the repository `.env`. This is useful for isolated environments, CI runners,
or per-environment configs kept outside the checkout.

Provide the path in one of two ways:

- **CLI flag:** `--config <path>` (also accepts `--config=<path>`)
- **Environment variable:** `CONFIG_FILE=<path>`

# 2. Notify stakeholders
# 3. Investigate issue
# 4. Deploy fix or restore from backup
```

### Contract Upgrade
```bash
# Via flag
./scripts/initialize-contract.sh --config "/path/with spaces/my.env"

# Via environment variable
CONFIG_FILE="/path/with spaces/my.env" ./scripts/initialize-contract.sh
```

### Precedence

Configuration path resolution follows this order (highest priority first):

1. Explicit `--config` CLI flag
2. `CONFIG_FILE` environment variable
3. Default repository `.env` (repository root)

If no explicit path is supplied, the scripts retain their original behavior and
use the repository `.env`. All path references are quoted, so paths containing
spaces are supported.

## Deployment artifact retention

The `.github/workflows/deploy-testnet.yml` workflow uploads the deployment
outputs (the `contract-ids-*.json` file and any deployment receipts) as a
workflow artifact. The upload step sets an explicit retention period via
`retention-days` so that deployment records are kept for a period aligned with
the operational recovery horizon rather than the repository default.

### Retention period

- The workflow uploads deployment records with `retention-days: 90`.
- This is the value configured on the artifact upload step in
  `.github/workflows/deploy-testnet.yml`. If you change it, update this document
  in the same change so the documented policy stays accurate.

### GitHub retention is bounded

GitHub artifact retention is capped by the repository/plan maximum and artifacts
are deleted automatically once the retention period elapses. The deployment
artifact is the workflow's only saved deployment output, so relying on GitHub
alone risks losing contract IDs and deployment evidence on a schedule unrelated
to your recovery needs.

### Archiving beyond GitHub retention

Operators must archive deployment records to durable storage **before** the
GitHub retention period expires. Recommended approaches:

- Copy the downloaded `contract-ids-*.json` (and any deployment receipts) to an
  internal object store or bucket managed by the team.
- Attach the records to a GitHub Release as a release asset for the deployed
  version, which is retained independently of workflow artifact expiry.
- Record the archive location (bucket path or release URL) in the deployment
  log or runbook so it can be found during incident recovery.

Download artifacts promptly after a deployment and archive them as part of the
deployment checklist.

### Keep signing credentials out of logs and artifacts

Logs and artifact contents must never contain signing credentials. The deployer
secret is only ever passed via stdin to `stellar keys add`; it is never written
to the workspace, echoed to logs, or included in uploaded artifacts. When
archiving deployment records, verify that the archived files contain only
contract IDs and deployment evidence, not secrets or keys.

## Testnet reset recovery for stored contract IDs

Stellar resets the public testnet periodically (typically quarterly), wiping
all ledger state, accounts, uploaded WASM hashes, and deployed contract
instances. After a reset, every contract address recorded in
`contract-ids-testnet.json` and every completed stage recorded in
`init-receipt-testnet.json` refers to state that no longer exists on-chain.

### Detecting a stale testnet deployment

You have hit a testnet reset (or stale contract ID manifest) if any of the
following occur:

- `stellar contract invoke` or SDK calls fail with `Contract not found`,
  `MissingValue`, or an expired/non-existent instance ledger entry.
- The `deployer_address` recorded in `contract-ids-testnet.json` returns 404
  on Horizon/Soroban RPC because the account was wiped during the reset.
- `scripts/initialize-all-contracts.sh testnet` reports stages as already
  confirmed from a pre-reset `init-receipt-testnet.json` even though the
  contracts are absent on the fresh ledger.

### Step-by-step recovery procedure

1. **Archive the previous manifest (optional audit trail):**
   Back up `contract-ids-testnet.json` and any existing `init-receipt-testnet.json`
   if you need to preserve historical testnet deployment IDs for incident or QA
   traceability.

2. **Clear stale local initialization receipts:**
   Because `scripts/initialize-all-contracts.sh` skips confirmed stages by
   default (`RESUME_INIT=true`), remove the stale receipt before re-initializing
   so every contract is initialized on the new ledger:

   ```bash
   rm -f init-receipt-testnet.json
   ```

   Alternatively, force a full re-run without deleting the file by setting
   `RESUME_INIT=false`.

3. **Re-fund the deployer account on the fresh testnet:**
   Verify the configured `deployer` identity (or `DEPLOYER_IDENTITY`) and fund
   it via Friendbot:

   ```bash
   stellar keys fund "${DEPLOYER_IDENTITY:-deployer}" --network testnet
   ```

4. **Re-deploy all contracts and regenerate `contract-ids-testnet.json`:**
   Run the full deployment script to compile (`wasm32v1-none`) or deploy
   prebuilt WASM artifacts and overwrite `contract-ids-testnet.json` with fresh
   contract IDs, `deployed_at` timestamp, and `artifacts.*.wasm_sha256` digests:

   ```bash
   ./scripts/deploy-all-contracts.sh testnet
   ```

   To supply an external configuration file or prebuilt WASM directory:

   ```bash
   ./scripts/deploy-all-contracts.sh testnet --config /path/to/testnet.env --wasm-dir ./target/wasm32v1-none/release
   ```

5. **Re-initialize and cross-wire all contracts:**
   Run the initialization script against the regenerated `contract-ids-testnet.json`:

   ```bash
   RESUME_INIT=false ./scripts/initialize-all-contracts.sh testnet
   ```

   If `ADMIN_ADDRESS` is a multisig account distinct from the local signing
   identity, pass `ALLOW_MULTISIGNER_ADMIN=true` as documented in
   `scripts/initialize-all-contracts.sh`.

6. **Update downstream consumers and commit the refreshed manifest:**
   - Verify `contract-ids-testnet.json` lists valid IDs for all five contracts
     (`escrow_contract`, `delivery_contract`, `fleet_management_contract`,
     `dispute_resolution_contract`, and `identity_reputation_contract`) along
     with non-empty `source_revision` and `wasm_sha256` entries.
   - Update any backend services, frontend `.env` files, or TypeScript SDK
     configurations that cache the old contract IDs.
   - Commit the updated `contract-ids-testnet.json` (never commit `.env` or
     signing keys) and archive the new deployment receipt per the retention
     policy above.
