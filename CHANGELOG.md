# Changelog

All notable changes to FaniLab Smart Contracts will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Breaking
- Shared `Unauthorized`, `AlreadyInitialized`, `NotInitialized`, `InvalidState`, `DeliveryNotFound`, `InsufficientFunds`, `DuplicateDelivery`, and `TimelockNotElapsed` failures now consistently use `FaniLabError` across contracts instead of contract-specific duplicate variants. `TimelockNotElapsed` is assigned shared code 13; integrations should resolve these shared errors against the `FaniLabError` mapping.

### Security
- `identity_reputation_contract::increase_reputation` and `award_reputation` now reject with `InvalidState` while the target driver is suspended, freezing a suspended driver's profile so no reputation can be earned until `reinstate_driver` restores it. `decrease_reputation` is deliberately **not** gated — disciplinary penalties (e.g. a dispute ruling against the driver) must still land while a driver is suspended, otherwise suspension would shield wrongdoers from punishment. Regression tests pin the gate, the penalty exemption, and that reinstatement resumes scoring from the preserved score.
- **BREAKING (authorization):** `delivery_contract::raise_dispute` is now callable only by the configured `dispute_resolution_contract`; the sender / recipient / driver checks are removed (Issue #444). Previously any involved party could pause the escrow directly, which skipped the dispute state machine entirely: no `DisputeCase` was recorded, and because every admin resolution entry point requires one, the escrow funds were permanently locked and unrecoverable. Authentication of the human party is now solely the dispute contract's responsibility.
- **BREAKING (authorization):** `escrow_contract::raise_dispute` is now callable only by the configured `dispute_resolution_contract`, matching the gate `freeze_funds` already enforced (Issue #445). The same direct-invocation flaw let any party move an escrow to `Paused` with no resolvable dispute case, orphaning the locked funds.
- `escrow_contract::refund_escrow` no longer calls `identity_reputation_contract::decrease_reputation` itself when refunding out of `Holdback` (Issue #468). The escrow contract is not on the identity contract's `AuthorizedContract` allowlist — only the delivery and dispute contracts are — so the cross-call reverted with `Unauthorized`, making every Holdback refund impossible and the escrow's funds permanently locked. Reputation adjustments now happen exclusively in `dispute_resolution_contract`, which is on the allowlist: `resolve_dispute_refund_sender` already applies the penalty before settling the escrow, and a dispute-arbitrated Holdback refund takes exactly that path. A direct admin refund out of `Holdback` settles the funds without a reputation adjustment. The identity contract's `AuthorizedContract` allowlist itself is unchanged, so no contract gains new reputation-mutation authority.

### Fixed
- **BREAKING (contract interface):** `identity_reputation_contract::register_driver` is now idempotent, mirroring `register_user`: when a profile already exists it is returned unchanged (no event, no state mutation) instead of panicking with `AlreadyInitialized`. The suspension invariant still holds — a re-registering suspended driver gets their existing profile back, so a score reset remains impossible — and cross-contract callers no longer need defensive pre-checks: `fleet_management_contract::register_fleet` dropped its `has_driver_profile` guard, and the TypeScript SDK's `registerDriver` now returns the decoded `DriverProfile` (parity with `registerUser`).
- 31 previously-failing tests in `identity_reputation_contract`'s suite now pass: they used the bare `setup()` helper whose fake delivery address made the `require_escrow_not_paused` cross-call panic on the first storage read, so they are switched to the wired `setup_wired()` helper; the `NotInitialized` assertion of the dispute-contract getter test moved to a pre-init instance where it is actually reachable. The suite passes 81/81.
- `fleet_management_contract::confirm_fleet_treasury_update` now rejects a deactivated fleet with `FleetError::FleetInactive`, mirroring the check `update_fleet_treasury` already applies to the proposal (Issue #467). A treasury change proposed before `deactivate_fleet` could previously still be applied once its timelock elapsed — the confirmation is permissionless, so anyone could finalize it — mutating the `FleetProfile` of a deactivated fleet, whose core configuration is meant to stay frozen for historical auditing.
- **BREAKING (build):** restored the symbols `fleet_management_contract` referenced but never defined — `MAX_ROSTER_PAGE_SIZE`, the `FleetError::RosterFull` variant, and the local bindings used by the roster compaction in `remove_driver_from_fleet` — which made the crate fail to compile. All three are already documented in `docs/API.md` and exercised by the crate's own tests.
- **BREAKING (build):** `settlement_contract` passed `&u32` to `extend_ttl`, which takes `u32`; removed the extra borrows so the crate compiles.
- **BREAKING (build):** removed a duplicated `escrow_contract::has_escrow` definition that made the crate fail to compile on `main`.
- **BREAKING (build):** added the missing `DataKey::DisputeReputationReward` / `DataKey::DisputeSplitPenalty` variants and corrected the `DEFAULT_DISPUTE_REPUTATION_SPLIT_PENALTY` reference in `dispute_resolution_contract`, which also failed to compile on `main`.
- **BREAKING (contract interface):** `fleet_management_contract::get_fleet_roster` now takes `offset: u32, limit: u32` and returns a single page of the roster (Issue #442). The previous signature looped `0..total_active_drivers` and performed one persistent read per driver, which unconditionally exceeded Soroban's ledger read-entry limits once a fleet grew past a few hundred drivers. `limit` is clamped to the new `MAX_ROSTER_PAGE_SIZE` (100) and the page is clamped to the fleet's actual active driver count. Off-chain callers must page through the roster; the TypeScript SDK's `FleetManagementClient.getFleetRoster` was updated to pass `offset`/`limit` (`offset` defaults to 0, `limit` to 100).
- **BREAKING (observable behavior):** `fleet_management_contract::cancel_invite` no longer deletes the `DriverFleet` record; it transitions it to the terminal `DriverFleetStatus::Removed` state and extends its TTL, matching `remove_driver_from_fleet` (Issue #440). Cancelled invites therefore leave an on-chain audit trail instead of vanishing. `add_driver_to_fleet` already treats `Removed` as re-invitable, so immediate re-invitation still works, but `get_driver_fleet_status` now returns `Some(Removed)` instead of `None` for a cancelled invite.
- `fleet_management_contract::admin_reassign_fleet_owner` now discards any in-progress `DataKey::PendingTreasury` change, matching `admin_force_update_treasury` (Issue #441). Previously, an owner evicted during key compromise could leave a timelocked treasury redirect behind; because `confirm_fleet_treasury_update` is permissionless, anyone could finalize it once the timelock elapsed and hijack the fleet's payout address away from the new owner.
- TypeScript SDK `DriverProfile` now carries the contract's `status` field, and `decodeDriverProfile` decodes it into the new `DriverStatus` enum (Issue #439). Previously the field was silently dropped, making a suspended driver indistinguishable from an active one in client applications.
- **BREAKING (wire format):** `escrow_refunded` and `escrow_released` event topics now have a single, uniform payload shape across all emitters (`escrow_contract`).
  - `reclaim_expired_escrow` previously emitted `(events::escrow_refunded(&env), delivery_id)` as the topic tuple with a bare `(sender, amount)` payload. It now emits `(events::escrow_refunded(&env),)` with a typed `EscrowRefundedEvent { delivery_id, sender, amount }` payload, matching `refund_escrow`.
  - `release_holdback_escrow` previously emitted `(events::escrow_released(&env), delivery_id)` as the topic tuple with a bare `(driver, driver_amount, platform_fee)` payload. It now emits `(events::escrow_released(&env),)` with a typed `EscrowReleasedEvent { delivery_id, driver, amount, platform_fee }` payload, matching `release_escrow`.
  - Off-chain consumers subscribing to these topics must update their decoders to use the typed struct form. The `delivery_id` field is now in the payload rather than the topic. No information is lost — `EscrowReleasedEvent` and `EscrowRefundedEvent` already carried all relevant fields. (Fixes #287.)

### Added
- `scripts/inspection/dispute-resolution-get-pending-delivery-contract.sh` — read-only terminal command that reports the timelocked delivery-contract change pending confirmation in the dispute resolution contract (`dispute_resolution_contract::get_pending_delivery_contract`) for a given network and contract address (Issue #981).
- `scripts/inspection/dispute-resolution-is-admin.sh` — read-only terminal command that reports whether a given address holds an admin role in the dispute resolution contract (`dispute_resolution_contract::is_admin`), taking the network, the deployed contract address, and the admin candidate (Issue #978).
- `scripts/inspection/delivery-get-escrow-contract.sh` — read-only terminal command that reports the escrow contract address a deployed delivery contract is wired to (`delivery_contract::get_escrow_contract`) for a given network and contract address (Issue #977).
- `scripts/inspection/delivery-get-require-kyc.sh` — read-only terminal command that reports the delivery contract's current KYC-assignment gate (`delivery_contract::get_require_kyc`) for a given network and contract address, so operators no longer hand-build a contract invocation (Issue #976).
- `shared_types::events` now exports a `pub const` string identifier for **all** 49 event topics (previously only the first eight had one; the rest were inline literals inside their helper functions, so indexers had no named identifier and a rename would drift silently). A `shared_types` test pins every const against the `Symbol` its helper produces.
- `settlement_contract` test coverage for the previously untested surface: `init` (stores admin + escrow, read back via both getters), duplicate-initialization rejection with `AlreadyInitialized` (original state preserved), `get_admin` pre-init `NotInitialized`, and all three `execute_settlement_swap` paths (pre-init `NotInitialized`, non-escrow caller `Unauthorized`, escrow caller hitting the `SwapNotImplemented` production guard).
- `delivery_contract::set_escrow_contract(admin, escrow_contract)` — admin-gated setter that repoints the escrow contract the delivery contract cross-calls (Issue #443). Previously the address was written once at `init`, permanently freezing the peer and forcing a redeployment of this contract (and every delivery record) for any escrow upgrade.
- `delivery_contract::set_dispute_resolution_contract(admin, dispute_contract)` / `get_dispute_resolution_contract()` — pin and read back the dispute contract that gates `raise_dispute` (Issue #444). TypeScript SDK: `DeliveryClient.setDisputeResolutionContract` / `getDisputeResolutionContract`.
- `fleet_management_contract::MAX_ROSTER_PAGE_SIZE` (100) — hard per-call cap on how many roster entries a single paginated `get_fleet_roster` invocation may read (Issue #442)
- `escrow_contract::clear_fleet_management_contract(admin)` — admin-gated, mirrors `clear_settlement_contract`: unsets a configured fleet-management contract so `get_fleet_management_contract` returns `None` and payouts for fleet-linked escrows go directly to the driver; a no-op that still succeeds when nothing is configured (Issue #239). No `clear_dispute_resolution_contract` counterpart is provided — clearing it would permanently disable `freeze_funds`; the documented remedy is to repoint via `set_dispute_resolution_contract` (decision recorded in `docs/API.md`)
- `dispute_resolution_contract`: `add_admin` / `remove_admin` now emit `admin_added` / `admin_removed` events carrying `(caller, affected_admin)` so roster changes are observable on-chain (Issue #212)
- Full test module for `dispute_resolution_contract::force_resolve_dispute` — timing boundaries (before / exactly at / after the resolution window), authorization for each delivery party and a non-party, the open-dispute precondition, populated `resolved_at`/`resolved_by`, and a near-`u64::MAX` resolution limit that no longer overflows (Issue #213)
- Regression tests that `resolve_dispute_refund_sender` and `resolve_dispute_pay_driver` reject a non-`Paused` escrow before any state mutation or reputation adjustment, plus coverage that all three resolution entry points still succeed against a `Paused` escrow (Issue #211)
- Production-ready CI/CD pipeline with security audits
- CI: coverage upload now fails the build on error (`fail_ci_if_error: true`)
- CI: `cargo machete` step to detect unused dependencies automatically
- CI: `cargo outdated` step is now a hard gate (removed `continue-on-error`)
- Release: `release.yml` now validates that the pushed `vX.Y.Z` tag matches the version declared by every workspace crate (and that the crates agree with each other) before anything is built or published; a mismatch fails the workflow with a message naming both the tag and the manifest version (#246)
- Release: the "Contracts" list in the generated release notes is now derived from the built `*.wasm` artifacts — the same directory the checksum block is generated from — instead of a hand-maintained list, so it stays correct as workspace members are added or removed (#245)
- CI: all four workflows now declare explicit least-privilege `permissions` blocks — `contents: write` for the release job, `contents: read` everywhere else — so they behave correctly under either a read-only or read-write default token and bound the blast radius of a compromised action (#244)
- `identity_reputation_contract::has_driver_profile` query function for driver existence checks
- `shared_types::ttl` constants (`LEDGER_TTL_THRESHOLD`, `LEDGER_TTL_EXTEND_TO`) now used by `delivery_contract`, `dispute_resolution_contract`, `identity_reputation_contract`, and `fleet_management_contract` instead of hand-typed `518400, 518400` literals at every `extend_ttl` call site
- `fleet_management_contract::confirm_fleet_treasury_update` and `get_pending_treasury_update` to support a timelocked treasury change flow
- `delivery_contract::get_escrow_contract` — a read-only getter for the configured escrow contract address, matching the equivalent getter every other contract that stores a peer-contract address already had
- Regression tests proving the FA-2 dispute-resolution-bypass fix holds: an unauthorized caller cannot invoke `escrow_contract::freeze_funds`, and `delivery_contract::cancel_delivery` is rejected once a delivery has reached `Disputed`
- Cross-contract integration tests: a full delivery → escrow → dispute_resolution → identity_reputation chain asserting a driver's reputation score actually decreases on `resolve_dispute_refund_sender`, and a full escrow → fleet_management chain asserting an active fleet driver's payout is routed to the fleet treasury rather than the driver directly
- Regression tests for the `Holdback` refund invariant, including a full delivery → escrow → identity_reputation chain that confirms a delivery, asserts the escrow reaches `Holdback` with the driver's reputation credited, and proves the sender can no longer reclaim the funds — plus coverage that the admin refund, dispute/freeze, holdback release, and `Locked`-state refund paths all still work

### Changed
- `fleet_management_contract` and `identity_reputation_contract` now use `shared_types::is_admin`/`StorageKey::Admin` instead of their own local single-admin helpers, matching `escrow_contract` and `delivery_contract` (see ADR-011's addendum for why `shared_types::governance::AdminManager` was removed instead of adopted)
- `Makefile.windows` now builds against `wasm32v1-none` instead of the legacy `wasm32-unknown-unknown` target; CI's wasm-target drift check now also scans `Makefile.windows` and `.vscode/`
- `escrow_contract::create_escrow` now validates `token` matches the protocol-configured token
- `fleet_management_contract::register_fleet` now calls `register_driver` unconditionally — the defensive `has_driver_profile` pre-check it needed while `register_driver` could panic is obsolete now that registration is idempotent
- `fleet_management_contract::update_fleet_treasury` now only *proposes* a treasury change; it takes effect only after a 3-day timelock and an explicit `confirm_fleet_treasury_update` call, giving active drivers advance notice via the new `fleet_treasury_change_proposed` event
- `settlement_contract` source moved from `src/lib.rs` to the flat `lib.rs` layout used by the other five contracts, for structural consistency
- Replaced the crate-level `#![allow(deprecated)]` in all six contracts with `#[allow(deprecated)]` scoped to the individual functions that call the deprecated `events().publish()`, so future unrelated deprecations are no longer silently suppressed
- `release.yml` and `deploy-testnet.yml` now pass `--locked` to `cargo build`, matching `ci.yml`, so every build path resolves the committed `Cargo.lock` exactly (and fails instead of silently updating it if the lockfile is stale). The published WASM artifacts and their recorded checksums now correspond to the dependency set CI tested, and rebuilding a tag reproduces the same bytes (#242)
- `escrow_contract::constants::PROTOCOL_VERSION` now carries a doc comment stating that it is deliberately independent of the crate/package version and the release tag: the crate version and tag track source/artifact history and must agree, while `PROTOCOL_VERSION` only bumps on an on-chain-observable protocol change (#246)
- Enhanced CI pipeline with linting and testing
- Improved error handling across all contracts
- Optimized storage TTL management
- **Upgraded Soroban SDK from 22.0.1 to 27.0.0** with full ecosystem compatibility
- **Updated WASM build target from `wasm32-unknown-unknown` to `wasm32v1-none`** for Soroban SDK 27.0.0 compatibility
- **Pinned Rust toolchain to 1.81.0** in CI workflows for consistent compilation across environments
- Added `#[allow(deprecated)]` annotations for SDK 27.0.0 `env.events().publish()` API deprecation (remains functional)

### Fixed
- `escrow_contract::resolve_dispute_split` now applies the same platform-fee and payout-routing path used by other earnings settlements, so split resolutions no longer bypass the fleet treasury / settlement-contract routing logic and no longer skip the admin fee on the driver's share (Issue #271)
- `escrow_contract::create_escrows_batch` now accepts per-entry `fleet_id` values instead of hardcoding `None`, allowing batched escrows to use the same fleet routing that single-escrow creation already supports (Issue #272)
- `escrow_contract::EscrowError` now includes a dedicated `BatchTooLarge` variant so oversized batches return a specific, contract-appropriate error instead of overloading `InvalidState` (Issue #273)
- `shared_types::DeliveryCreatedEvent` no longer publishes a dead `amount` field, and the delivery creation events now emit the payload shape that actually matches the contract's semantics (Issue #274)
- `escrow_contract::create_escrows_batch` now increments `TotalLocked(token)` by the sum of the batch, matching `create_escrow`'s fund accounting so `sweep_untracked_balance` can no longer drain batch-created escrows as "untracked" surplus (Issue #188)
- `escrow_contract::create_escrows_batch` now enforces the same guards as `create_escrow`: the batch token must match `ProtocolConfig::token` (`InvalidToken`) and every element amount must be positive (`InvalidAmount`) (Issue #189)

### Removed
- **BREAKING:** `FaniLabError::EscrowLocked` (discriminant 7) and `FaniLabError::InvalidAddress` (discriminant 10) — dead error variants never returned by any contract in the workspace. Off-chain code matching on these discriminant values should be updated; the numeric codes are not reused by other variants.
- `escrow_contract::get_status` — dead stub that always returned `DeliveryStatus::Pending`. Use `get_escrow(id).status` instead.
- Comprehensive deployment documentation
- API reference documentation
- Security audit checklist
- Testing guide with coverage requirements
- Governance model documentation
- Issue and PR templates
- Automated dependency updates via Dependabot
- Code formatting standards (rustfmt.toml)
- License compliance checking (cargo-deny)
- Automated release workflow
- Settlement contract integration for currency swaps
- Two-step admin transfer process
- Dispute split resolution mechanism
- Driver reputation tracking system
- Delivery transit status tracking

### Security
- **`escrow_contract::refund_escrow` now treats `Holdback` as an admin-only refund state.** Once the recipient confirms delivery, `delivery_contract::confirm_delivery` moves the escrow to `Holdback` and the driver is credited reputation for the completed delivery. `refund_escrow` accepted `Holdback` as a refundable state but gated only `Paused` behind the admin check, so the sender could still call it directly on the escrow contract and reclaim the full amount after taking delivery — leaving the driver unpaid while their reputation credit stood. `Holdback` is now gated exactly like `Paused` (Issue #93 / FA-2): the admin arbitration and dispute paths out of `Holdback` are unchanged, and refunds from `Locked` — including `delivery_contract::cancel_delivery` — are unaffected
- Added balance verification before transfers
- Implemented checks-effects-interactions pattern
- Enhanced access control on admin functions
- Added input validation on all public functions

## [0.2.0] - 2024-12-XX

### Added
- Delivery contract with full lifecycle management
- Escrow contract with dispute resolution
- Shared types library for cross-contract compatibility
- Event system for off-chain indexing
- Basic test coverage

### Fixed
- Storage key collision issues
- State transition validation bugs

## [0.1.0] - 2024-11-XX

### Added
- Initial project structure
- Basic escrow functionality
- Cargo workspace configuration
- README and contributing guidelines

---

## Release Process

1. Update CHANGELOG.md with changes
2. Update version in Cargo.toml files
3. Create git tag: `git tag -a v1.0.0 -m "Release v1.0.0"`
4. Push tag: `git push origin v1.0.0`
5. GitHub Actions will create release automatically

## Version Guidelines

- **Major (X.0.0)**: Breaking changes, major features
- **Minor (0.X.0)**: New features, non-breaking changes
- **Patch (0.0.X)**: Bug fixes, minor improvements
