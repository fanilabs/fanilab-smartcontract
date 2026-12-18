# FaniLab Smart Contracts — Wave 9

The published batch is tracked in GitHub issues #377–#403. The held draft is recorded below.

## #49 — Direct invocation of `delivery_contract::raise_dispute` permanently bricks deliveries and locks escrow funds
**HELD — SECURITY DISCLOSURE**


### Category
security

### Priority
critical

### Labels
security, bug, priority: critical

### Description
1. **What is wrong:** `delivery_contract::raise_dispute` lacks access controls restricting it to the `dispute_resolution_contract`. It can be called directly by any delivery participant (sender, recipient, or driver).
2. **Where it exists:** `contracts/delivery_contract/lib.rs` (`raise_dispute`).
3. **Why it matters:** If a user calls `delivery_contract::raise_dispute` directly, the delivery transitions to `Disputed` and the escrow is `Paused`. However, no `DisputeCase` record is ever created in the `dispute_resolution_contract`. Once the delivery is `Disputed`, calling `dispute_resolution_contract::raise_dispute` panics with `InvalidState`. Consequently, the dispute can never be resolved and the escrow funds are permanently locked.
4. **Current behavior:** Direct invocation bypasses the `dispute_resolution_contract` lifecycle initialization.
5. **Expected behavior:** `delivery_contract::raise_dispute` must strictly enforce that the `caller` is the registered `dispute_resolution_contract`, forbidding direct user invocation.
6. **Relevant functions:** `delivery_contract::raise_dispute`, `dispute_resolution_contract::raise_dispute`.

### Acceptance Criteria
- [ ] Add an authorization check in `delivery_contract::raise_dispute` enforcing that the invoker is the configured `DisputeResolutionContract`.
- [ ] Add an integration test verifying that a direct call from a user panics with `Unauthorized`.
- [ ] Ensure the full `dispute_resolution_contract` flow still functions.



