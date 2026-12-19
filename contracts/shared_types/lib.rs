#![no_std]

use soroban_sdk::{contracterror, contracttype, Address, String};

/// Escrows at or above this raw-token amount require two distinct mediator
/// approvals before a dispute verdict may move funds.
pub const HIGH_VALUE_DISPUTE_THRESHOLD: i128 = 1_000_000;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum FaniLabError {
    /// Caller is not authorized to perform the requested action.
    Unauthorized = 1,
    /// Contract or protocol state has already been initialized.
    AlreadyInitialized = 2,
    /// Contract or protocol state has not been initialized yet.
    NotInitialized = 3,
    /// Delivery record or related escrow entry could not be found.
    DeliveryNotFound = 4,
    /// Requested operation is invalid for the current protocol state.
    InvalidState = 5,
    /// Contract balance is too low to complete the requested transfer.
    InsufficientFunds = 6,
    /// Delivery identifier already exists in protocol storage.
    DuplicateDelivery = 8,
    /// Provider or driver record could not be found.
    ProviderNotFound = 9,
    /// Protocol is paused and fund movements are halted.
    ProtocolPaused = 11,
    /// Requested operation would exceed a fixed capacity/growth limit
    /// (e.g. a bounded collection is already at its maximum length).
    LimitExceeded = 12,
    /// A requested timelocked operation was attempted before its delay elapsed.
    TimelockNotElapsed = 13,
    /// A pending driver invitation has passed its expiry timestamp and can no
    /// longer be accepted. The fleet may issue a fresh invitation instead.
    InviteExpired = 14,
}

// Event topic constants for on-chain event tracking
pub mod events {
    use soroban_sdk::{Env, Symbol};

    // Every event topic in this module has a matching exported `pub const`
    // string identifier so off-chain indexers and cross-contract callers can
    // reference topics by name instead of duplicating inline string literals
    // (which drift silently when a topic is renamed).

    // Delivery / escrow lifecycle topics
    pub const DELIVERY_CREATED: &str = "delivery_created";
    pub const ESCROW_FUNDED: &str = "escrow_funded";
    pub const DRIVER_ASSIGNED: &str = "driver_assigned";
    pub const DELIVERY_CONFIRMED: &str = "delivery_confirmed";
    pub const DELIVERY_METADATA_UPDATED: &str = "delivery_metadata_updated";
    pub const ESCROW_RELEASED: &str = "escrow_released";
    pub const DELIVERY_DISPUTED: &str = "delivery_disputed";
    pub const ESCROW_REFUNDED: &str = "escrow_refunded";
    pub const DISPUTE_RESOLVED: &str = "dispute_resolved";
    pub const DELIVERY_CANCELLED: &str = "delivery_cancelled";
    pub const DELIVERY_IN_TRANSIT: &str = "delivery_in_transit";

    // Fleet management topics
    pub const FLEET_REGISTERED: &str = "fleet_registered";
    pub const FLEET_TREASURY_UPDATED: &str = "fleet_treasury_updated";
    pub const FLEET_TREASURY_CHANGE_PROPOSED: &str = "fleet_treasury_change_proposed";
    pub const DRIVER_INVITED: &str = "driver_invited";
    pub const INVITE_ACCEPTED: &str = "invite_accepted";
    pub const DRIVER_REMOVED: &str = "driver_removed";
    pub const PAYOUT_ROUTING_FALLBACK: &str = "payout_routing_fallback";
    pub const FLEET_DEACTIVATED: &str = "fleet_deactivated";
    pub const FLEET_REACTIVATED: &str = "fleet_reactivated";
    pub const FLEET_OWNER_REASSIGNED: &str = "fleet_owner_reassigned";
    pub const FLEET_TREASURY_FORCE_UPDATED: &str = "fleet_treasury_force_updated";
    pub const FLEET_OWNER_REASSIGNMENT_CANCELLED: &str = "fleet_owner_reassignment_cancelled";
    pub const DRIVER_INVITE_EXPIRED: &str = "driver_invite_expired";
    pub const DRIVER_INVITE_REINVITED: &str = "driver_invite_reinvited";

    // Dispute resolution topics
    pub const DISPUTE_RAISED: &str = "dispute_raised";
    pub const EVIDENCE_ADDED: &str = "evidence_added";
    pub const DISPUTE_RESOLVED_REFUND: &str = "dispute_resolved_refund";
    pub const DISPUTE_RESOLVED_SPLIT: &str = "dispute_resolved_split";
    pub const DISPUTE_RESOLVED_PAYOUT: &str = "dispute_resolved_payout";
    pub const RESOLUTION_APPROVAL_REQUESTED: &str = "resolution_approval_requested";

    // Identity and reputation topics
    pub const DRIVER_REGISTERED: &str = "driver_registered";
    pub const DRIVER_SUSPENDED: &str = "driver_suspended";
    pub const DRIVER_REINSTATED: &str = "driver_reinstated";
    pub const USER_REGISTERED: &str = "user_registered";
    pub const KYC_STATUS_UPDATED: &str = "kyc_status_updated";
    pub const REPUTATION_INCREASED: &str = "reputation_increased";
    pub const REPUTATION_DECREASED: &str = "reputation_decreased";
    pub const REPUTATION_AWARDED: &str = "reputation_awarded";
    pub const AUTHORIZED_CONTRACT_UPDATED: &str = "authorized_contract_updated";
    pub const DELIVERY_CONTRACT_UPDATED: &str = "delivery_contract_updated";
    pub const DISPUTE_CONTRACT_UPDATED: &str = "dispute_contract_updated";
    pub const REPUTATION_CONFIG_UPDATED: &str = "reputation_config_updated";

    // Protocol/admin lifecycle topics
    pub const PROTOCOL_INITIALIZED: &str = "protocol_initialized";
    pub const FEE_UPDATED: &str = "fee_updated";
    pub const SLIPPAGE_TOLERANCE_UPDATED: &str = "slippage_tolerance_updated";
    pub const SETTLEMENT_CONTRACT_PROPOSED: &str = "settlement_contract_proposed";
    pub const SETTLEMENT_CONTRACT_UPDATED: &str = "settlement_contract_updated";
    pub const DRIVER_PREFERENCE_UPDATED: &str = "driver_preference_updated";
    pub const ESCROW_CONTRACT_UPDATED: &str = "escrow_contract_updated";
    pub const ADMIN_TRANSFERRED: &str = "admin_transferred";
    pub const PROTOCOL_PAUSE_STATUS_CHANGED: &str = "protocol_pause_status_changed";
    pub const DELIVERY_CONTRACT_INITIALIZED: &str = "delivery_contract_initialized";

    pub fn delivery_created(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_CREATED)
    }

    pub fn escrow_funded(env: &Env) -> Symbol {
        Symbol::new(env, ESCROW_FUNDED)
    }

    pub fn driver_assigned(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_ASSIGNED)
    }

    pub fn delivery_confirmed(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_CONFIRMED)
    }

    pub fn delivery_metadata_updated(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_METADATA_UPDATED)
    }

    pub fn escrow_released(env: &Env) -> Symbol {
        Symbol::new(env, ESCROW_RELEASED)
    }

    pub fn escrow_refunded(env: &Env) -> Symbol {
        Symbol::new(env, ESCROW_REFUNDED)
    }

    pub fn delivery_disputed(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_DISPUTED)
    }

    pub fn dispute_resolved(env: &Env) -> Symbol {
        Symbol::new(env, DISPUTE_RESOLVED)
    }

    pub fn delivery_cancelled(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_CANCELLED)
    }

    pub fn delivery_in_transit(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_IN_TRANSIT)
    }

    // Fleet management events
    pub fn fleet_registered(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_REGISTERED)
    }

    pub fn fleet_treasury_updated(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_TREASURY_UPDATED)
    }

    pub fn fleet_treasury_change_proposed(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_TREASURY_CHANGE_PROPOSED)
    }

    pub fn driver_invited(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_INVITED)
    }

    pub fn invite_accepted(env: &Env) -> Symbol {
        Symbol::new(env, INVITE_ACCEPTED)
    }

    pub fn driver_removed(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_REMOVED)
    }

    pub fn payout_routing_fallback(env: &Env) -> Symbol {
        Symbol::new(env, PAYOUT_ROUTING_FALLBACK)
    }

    pub fn fleet_deactivated(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_DEACTIVATED)
    }

    /// Emitted when a fleet is restored from Inactive back to Active status.
    pub fn fleet_reactivated(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_REACTIVATED)
    }

    /// Emitted when the contract admin reassigns a fleet's owner address
    /// (e.g. after the original owner key is lost or compromised).
    pub fn fleet_owner_reassigned(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_OWNER_REASSIGNED)
    }

    /// Emitted when the contract admin force-updates a fleet's treasury
    /// address, bypassing the normal owner-initiated timelock flow.
    pub fn fleet_treasury_force_updated(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_TREASURY_FORCE_UPDATED)
    }

    /// Emitted when a pending owner-recovery proposal is explicitly withdrawn
    /// by the admin, clearing the pending target without naming a replacement.
    pub fn fleet_owner_reassignment_cancelled(env: &Env) -> Symbol {
        Symbol::new(env, FLEET_OWNER_REASSIGNMENT_CANCELLED)
    }

    /// Emitted when a pending driver invitation is observed to have expired
    /// (e.g. an acceptance attempt is rejected because the invitation lapsed).
    pub fn driver_invite_expired(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_INVITE_EXPIRED)
    }

    /// Emitted when a fleet re-invites a driver whose previous invitation had
    /// expired, replacing the stale pending record with a fresh expiry.
    pub fn driver_invite_reinvited(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_INVITE_REINVITED)
    }

    // Dispute resolution events
    pub fn dispute_raised(env: &Env) -> Symbol {
        Symbol::new(env, DISPUTE_RAISED)
    }

    pub fn evidence_added(env: &Env) -> Symbol {
        Symbol::new(env, EVIDENCE_ADDED)
    }

    pub fn dispute_resolved_refund(env: &Env) -> Symbol {
        Symbol::new(env, DISPUTE_RESOLVED_REFUND)
    }

    pub fn dispute_resolved_split(env: &Env) -> Symbol {
        Symbol::new(env, DISPUTE_RESOLVED_SPLIT)
    }

    pub fn dispute_resolved_payout(env: &Env) -> Symbol {
        Symbol::new(env, DISPUTE_RESOLVED_PAYOUT)
    }

    /// Emitted when the first mediator approves a high-value resolution and a
    /// second distinct approval is required. Carries the proposed verdict so
    /// observers can distinguish competing proposals.
    pub fn resolution_approval_requested(env: &Env) -> Symbol {
        Symbol::new(env, RESOLUTION_APPROVAL_REQUESTED)
    }

    // Identity and reputation events
    pub fn driver_registered(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_REGISTERED)
    }

    pub fn driver_suspended(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_SUSPENDED)
    }

    pub fn driver_reinstated(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_REINSTATED)
    }

    pub fn user_registered(env: &Env) -> Symbol {
        Symbol::new(env, USER_REGISTERED)
    }

    pub fn kyc_status_updated(env: &Env) -> Symbol {
        Symbol::new(env, KYC_STATUS_UPDATED)
    }

    pub fn reputation_increased(env: &Env) -> Symbol {
        Symbol::new(env, REPUTATION_INCREASED)
    }

    pub fn reputation_decreased(env: &Env) -> Symbol {
        Symbol::new(env, REPUTATION_DECREASED)
    }

    pub fn reputation_awarded(env: &Env) -> Symbol {
        Symbol::new(env, REPUTATION_AWARDED)
    }

    // Identity/admin configuration events (Issue #465). These privileged
    // setters control which contracts may mint or slash reputation and how
    // scores are computed, so every change must be observable on-chain.
    pub fn authorized_contract_updated(env: &Env) -> Symbol {
        Symbol::new(env, AUTHORIZED_CONTRACT_UPDATED)
    }

    pub fn delivery_contract_updated(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_CONTRACT_UPDATED)
    }

    pub fn identity_reputation_contract_updated(env: &Env) -> Symbol {
        Symbol::new(env, "identity_reputation_contract_updated")
    }

    pub fn dispute_contract_updated(env: &Env) -> Symbol {
        Symbol::new(env, DISPUTE_CONTRACT_UPDATED)
    }

    pub fn reputation_config_updated(env: &Env) -> Symbol {
        Symbol::new(env, REPUTATION_CONFIG_UPDATED)
    }

    // Protocol/admin lifecycle events. These previously used raw inline
    // Symbol::new(&env, "PascalCase") calls at each contract's call site
    // instead of going through this module, the one place in the codebase
    // that mixed casing conventions for event topics (Issue #47).
    pub fn protocol_initialized(env: &Env) -> Symbol {
        Symbol::new(env, PROTOCOL_INITIALIZED)
    }

    pub fn fee_updated(env: &Env) -> Symbol {
        Symbol::new(env, FEE_UPDATED)
    }

    /// Emitted by `escrow_contract::update_slippage_tolerance` so indexers
    /// can track protocol slippage-constraint history off-chain (Issue #469).
    pub fn slippage_tolerance_updated(env: &Env) -> Symbol {
        Symbol::new(env, SLIPPAGE_TOLERANCE_UPDATED)
    }

    pub fn settlement_contract_proposed(env: &Env) -> Symbol {
        // Soroban Symbol values are capped at 32 bytes; the fuller
        // "settlement_contract_change_proposed" (35 bytes) exceeds that.
        Symbol::new(env, SETTLEMENT_CONTRACT_PROPOSED)
    }

    pub fn settlement_contract_updated(env: &Env) -> Symbol {
        Symbol::new(env, SETTLEMENT_CONTRACT_UPDATED)
    }

    /// Emitted by `settlement_contract::set_driver_preference` so indexers
    /// can track driver payout preference changes (Issue #589).
    pub fn driver_preference_updated(env: &Env) -> Symbol {
        Symbol::new(env, DRIVER_PREFERENCE_UPDATED)
    }

    /// Emitted by `settlement_contract::set_escrow_contract` so indexers can
    /// track escrow contract address rotations (Issue #588).
    pub fn escrow_contract_updated(env: &Env) -> Symbol {
        Symbol::new(env, ESCROW_CONTRACT_UPDATED)
    }

    pub fn admin_transferred(env: &Env) -> Symbol {
        Symbol::new(env, ADMIN_TRANSFERRED)
    }

    pub fn admin_proposed(env: &Env) -> Symbol {
        Symbol::new(env, "admin_proposed")
    }

    pub fn admin_proposal_cancelled(env: &Env) -> Symbol {
        Symbol::new(env, "admin_proposal_cancelled")
    }

    pub fn protocol_pause_status_changed(env: &Env) -> Symbol {
        Symbol::new(env, PROTOCOL_PAUSE_STATUS_CHANGED)
    }

    pub fn delivery_contract_initialized(env: &Env) -> Symbol {
        Symbol::new(env, DELIVERY_CONTRACT_INITIALIZED)
    }
}

pub mod ttl {
    pub const LEDGER_TTL_THRESHOLD: u32 = 518400;
    pub const LEDGER_TTL_EXTEND_TO: u32 = 1036800;
}

pub const SETTLEMENT_SWAP_DEADLINE_WINDOW_SECONDS: u64 = 300;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryCreatedEvent {
    /// Unique protocol delivery identifier created by the delivery contract.
    pub delivery_id: u64,
    /// Address that created and funds the delivery request.
    pub sender: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowFundedEvent {
    /// Delivery identifier whose escrow was funded.
    pub delivery_id: u64,
    /// Address that transferred tokens into escrow.
    pub sender: Address,
    /// Token contract address used for the escrow balance.
    pub token: Address,
    /// Amount transferred into escrow.
    pub amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverAssignedEvent {
    /// Delivery identifier assigned to a driver.
    pub delivery_id: u64,
    /// Driver address assigned to complete the delivery.
    pub driver: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryConfirmedEvent {
    /// Delivery identifier confirmed by the recipient.
    pub delivery_id: u64,
    /// Recipient address that confirmed completion.
    pub recipient: Address,
    /// Ledger timestamp when delivery completion was confirmed.
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowReleasedEvent {
    /// Delivery identifier whose escrow was released.
    pub delivery_id: u64,
    /// Driver address receiving released escrow funds.
    pub driver: Address,
    /// Amount released to the driver.
    pub amount: i128,
    /// Platform fee withheld during release.
    pub platform_fee: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryDisputedEvent {
    /// Delivery identifier moved into dispute handling.
    pub delivery_id: u64,
    /// Address that raised or recorded the dispute.
    pub reporter: Address,
    /// Ledger timestamp when the dispute was recorded.
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowRefundedEvent {
    /// Delivery identifier whose escrow was refunded.
    pub delivery_id: u64,
    /// Original sender address receiving refunded funds.
    pub sender: Address,
    /// Amount returned to the sender.
    pub amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolvedEvent {
    /// Delivery identifier whose dispute was resolved.
    pub delivery_id: u64,
    /// Admin address that resolved the dispute.
    pub resolver: Address,
}

// ── Fleet management event payloads ──────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetRegisteredEvent {
    /// Newly assigned fleet identifier.
    pub fleet_id: u64,
    /// Address of the fleet owner.
    pub owner: Address,
    /// Treasury wallet address for payouts.
    pub treasury: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetTreasuryUpdatedEvent {
    /// Fleet identifier whose treasury was updated.
    pub fleet_id: u64,
    /// Fleet owner address that authorized the change.
    pub owner: Address,
    /// New treasury wallet address.
    pub treasury: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetTreasuryChangeProposedEvent {
    /// Fleet identifier whose treasury change was proposed.
    pub fleet_id: u64,
    /// Fleet owner address that proposed the change.
    pub owner: Address,
    /// Current (still-active) treasury wallet address.
    pub current_treasury: Address,
    /// Proposed new treasury wallet address.
    pub proposed_treasury: Address,
    /// Ledger timestamp after which the change may be confirmed.
    pub activates_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverInvitedEvent {
    /// Fleet the driver was invited to.
    pub fleet_id: u64,
    /// Driver address that received the invite.
    pub driver: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteAcceptedEvent {
    /// Fleet the driver accepted membership in.
    pub fleet_id: u64,
    /// Driver address that accepted the invite.
    pub driver: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverRemovedEvent {
    /// Fleet the driver was removed from.
    pub fleet_id: u64,
    /// Driver address that was removed.
    pub driver: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayoutRoutingFallbackEvent {
    /// Fleet whose missing profile caused the fallback.
    pub fleet_id: u64,
    /// Driver receiving the payout directly.
    pub driver: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetDeactivatedEvent {
    /// Fleet identifier that was deactivated.
    pub fleet_id: u64,
    /// Address that authorized the deactivation (owner or admin).
    pub caller: Address,
}

/// Emitted by `reactivate_fleet` when an inactive fleet is restored to
/// operational status by the fleet owner or contract admin.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetReactivatedEvent {
    /// Fleet identifier that was reactivated.
    pub fleet_id: u64,
    /// Address that authorized the reactivation (owner or admin).
    pub caller: Address,
}

/// Emitted when the target accepts an admin-proposed owner reassignment.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetOwnerReassignedEvent {
    /// Fleet whose ownership was reassigned.
    pub fleet_id: u64,
    /// Admin address that performed the reassignment.
    pub admin: Address,
    /// Previous owner address that was replaced.
    pub old_owner: Address,
    /// New owner address that was assigned.
    pub new_owner: Address,
}

/// Emitted by `admin_force_update_treasury` — admin-initiated treasury
/// override that bypasses the owner-initiated timelock.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetTreasuryForceUpdatedEvent {
    /// Fleet whose treasury was forcibly updated.
    pub fleet_id: u64,
    /// Admin address that performed the override.
    pub admin: Address,
    /// Previous treasury address.
    pub old_treasury: Address,
    /// New treasury address.
    pub new_treasury: Address,
}

/// Emitted when a pending owner-recovery proposal is explicitly cancelled by
/// the admin. The fleet owner, signer configuration and treasury are left
/// untouched; only the pending target is cleared.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FleetOwnerReassignmentCancelledEvent {
    /// Fleet whose pending owner reassignment was cancelled.
    pub fleet_id: u64,
    /// Admin address that cancelled the proposal.
    pub admin: Address,
    /// The pending owner target that was discarded.
    pub cancelled_new_owner: Address,
}

/// Emitted when a pending driver invitation is rejected because it has passed
/// its recorded expiry timestamp.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverInviteExpiredEvent {
    /// Fleet the expired invitation belonged to.
    pub fleet_id: u64,
    /// Driver address whose invitation had expired.
    pub driver: Address,
    /// Ledger timestamp at which the invitation expired.
    pub expired_at: u64,
}

/// Emitted when a fleet issues a fresh invitation to a driver whose previous
/// invitation had expired.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverInviteReinvitedEvent {
    /// Fleet issuing the fresh invitation.
    pub fleet_id: u64,
    /// Driver address being re-invited.
    pub driver: Address,
    /// Ledger timestamp at which the new invitation expires.
    pub expires_at: u64,
}

// ── Dispute resolution event payloads ────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeRaisedEvent {
    /// Delivery identifier the dispute was raised on.
    pub delivery_id: u64,
    /// Address that raised the dispute.
    pub caller: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolvedRefundEvent {
    /// Delivery identifier whose dispute was resolved with a refund.
    pub delivery_id: u64,
    /// Admin address that resolved the dispute.
    pub caller: Address,
    /// Driver address penalized by the resolution.
    pub driver: Address,
    /// Reputation penalty applied to the driver.
    pub penalty: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolvedSplitEvent {
    /// Delivery identifier whose dispute was resolved with a split.
    pub delivery_id: u64,
    /// Admin address that resolved the dispute.
    pub caller: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolvedPayoutEvent {
    /// Delivery identifier whose dispute was resolved with driver payout.
    pub delivery_id: u64,
    /// Admin address that resolved the dispute.
    pub caller: Address,
}

/// Emitted when the first mediator approves a high-value resolution and a
/// second distinct approval is still required. Unlike the legacy
/// caller+amount payload, this carries the proposed verdict (and split basis
/// points when applicable) so observers can distinguish competing proposals.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingResolutionRequestedEvent {
    /// Delivery identifier the pending resolution applies to.
    pub delivery_id: u64,
    /// First mediator that approved the proposed resolution.
    pub caller: Address,
    /// Escrow amount under dispute at the time of the request.
    pub amount: i128,
    /// Proposed verdict awaiting a second approval.
    pub verdict: ResolutionVerdict,
    /// Split basis points when `verdict` is `ResolutionVerdict::Split`.
    pub split_bps: Option<u32>,
}

// ── Identity and reputation event payloads ───────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverRegisteredEvent {
    /// Driver address that was registered.
    pub driver: Address,
    /// Initial KYC verification status at registration.
    pub kyc_verified: bool,
    /// Starting reputation score.
    pub starting_score: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverSuspendedEvent {
    /// Driver address whose profile was suspended.
    pub driver: Address,
    /// Address that performed the suspension (admin or authorized contract).
    pub admin: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverReinstatedEvent {
    /// Driver address whose profile was reinstated.
    pub driver: Address,
    /// Admin address that performed the reinstatement.
    pub admin: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverPreferenceUpdatedEvent {
    /// Driver address whose preference was updated.
    pub driver: Address,
    /// New target token address for payouts.
    pub target_token: Address,
    /// Ledger timestamp of the update.
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowContractUpdatedEvent {
    /// Admin address that performed the update.
    pub admin: Address,
    /// New escrow contract address.
    pub new_escrow: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UserRegisteredEvent {
    /// User address that was registered.
    pub user: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KycStatusUpdatedEvent {
    /// Driver address whose KYC status was updated.
    pub driver: Address,
    /// New KYC verification state.
    pub kyc_verified: bool,
}

/// Emitted when a driver's reputation score is increased.
///
/// # Compatibility
/// `points` is retained for backward compatibility and always carries the
/// *requested* adjustment (pre-clamp). Because reputation mutations clamp the
/// stored score to the allowed range, `points` alone cannot describe the
/// actual state change at the ceiling. Consumers that need to reconstruct
/// scores from events must use `applied_delta`, `previous_score`, and
/// `new_score`, which describe the clamped transition and always satisfy
/// `previous_score as i64 + applied_delta as i64 == new_score as i64`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationIncreasedEvent {
    /// Driver address whose reputation was increased.
    pub driver: Address,
    /// Delivery identifier that triggered the change.
    pub delivery_id: u64,
    /// Requested points added to the driver's reputation score (pre-clamp).
    pub points: u32,
    /// Actual signed change applied to the stored score after clamping.
    pub applied_delta: i32,
    /// Driver's reputation score before the mutation.
    pub previous_score: u32,
    /// Driver's reputation score after the mutation.
    pub new_score: u32,
}

/// Emitted when a driver's reputation score is decreased.
///
/// # Compatibility
/// `points` is retained for backward compatibility and always carries the
/// *requested* deduction (pre-clamp). Because reputation mutations clamp the
/// stored score to the allowed range, `points` alone cannot describe the
/// actual state change at the floor. Consumers that need to reconstruct
/// scores from events must use `applied_delta`, `previous_score`, and
/// `new_score`, which describe the clamped transition and always satisfy
/// `previous_score as i64 + applied_delta as i64 == new_score as i64`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationDecreasedEvent {
    /// Driver address whose reputation was decreased.
    pub driver: Address,
    /// Requested points deducted from the driver's reputation score (pre-clamp).
    pub points: u32,
    /// Actual signed change applied to the stored score after clamping
    /// (zero or negative).
    pub applied_delta: i32,
    /// Driver's reputation score before the mutation.
    pub previous_score: u32,
    /// Driver's reputation score after the mutation.
    pub new_score: u32,
}

/// Emitted when a driver receives a flat reputation award.
///
/// # Compatibility
/// `points` is retained for backward compatibility and always carries the
/// *requested* award (pre-clamp). Because reputation mutations clamp the
/// stored score to the allowed range, `points` alone cannot describe the
/// actual state change at the ceiling. Consumers that need to reconstruct
/// scores from events must use `applied_delta`, `previous_score`, and
/// `new_score`, which describe the clamped transition and always satisfy
/// `previous_score as i64 + applied_delta as i64 == new_score as i64`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationAwardedEvent {
    /// Driver address that received a flat reputation award.
    pub driver: Address,
    /// Requested points added to the driver's reputation score (pre-clamp).
    pub points: u32,
    /// Actual signed change applied to the stored score after clamping.
    pub applied_delta: i32,
    /// Driver's reputation score before the mutation.
    pub previous_score: u32,
    /// Driver's reputation score after the mutation.
    pub new_score: u32,
}
=======

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub struct DeliveryId(pub u64);

impl DeliveryId {
    pub fn new(value: u64) -> Self {
        Self(value)
    }

    pub fn value(self) -> u64 {
        self.0
    }
}

impl From<u64> for DeliveryId {
    fn from(value: u64) -> Self {
        Self::new(value)
    }
}

impl From<DeliveryId> for u64 {
    fn from(value: DeliveryId) -> Self {
        value.0
    }
}

impl PartialEq<u64> for DeliveryId {
    fn eq(&self, other: &u64) -> bool {
        self.0 == *other
    }
}

impl PartialEq<DeliveryId> for u64 {
    fn eq(&self, other: &DeliveryId) -> bool {
        *self == other.0
    }
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum DeliveryStatus {
    Pending,
    Active,
    InTransit,
    Delivered,
    Disputed,
    Cancelled,
    Resolved,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryRecord {
    pub delivery_id: DeliveryId,
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>,
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub delivered_at: Option<u64>,
    pub transit_started_at: Option<u64>,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum EscrowState {
    Locked,
    Holdback,
    Released,
    Refunded,
    Paused,
    Split,
}

pub type EscrowStatus = EscrowState;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolConfig {
    pub token: Address,
    pub platform_fee_bps: u32,
    pub protocol_version: u32,
    pub slippage_tolerance_bps: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StorageKey {
    /// Instance storage for the shared admin address.
    Admin,
    /// Persistent storage for a delivery record.
    Delivery(DeliveryId),
    /// Persistent storage for an escrow record.
    Escrow(DeliveryId),
    /// Persistent storage for a driver profile.
    DriverProfile(Address),
    /// Instance storage for protocol-wide configuration.
    ProtocolConfig,
}

pub fn delivery_key(id: impl Into<DeliveryId>) -> StorageKey {
    StorageKey::Delivery(id.into())
}

pub fn escrow_key(id: impl Into<DeliveryId>) -> StorageKey {
    StorageKey::Escrow(id.into())
}

/// Returns `true` when `caller` matches the admin stored under
/// `StorageKey::Admin` in **instance** storage.
///
/// Returns `false` — rather than panicking — when the contract has not yet
/// been initialised.  This is intentional: `escrow_contract`,
/// `delivery_contract`, `fleet_management_contract`, and
/// `identity_reputation_contract` all share this single source-of-truth so
/// the pre-init behaviour is always consistent (ADR-003).
///
/// `dispute_resolution_contract` is the one exception: it supports multiple
/// simultaneous admins with a last-admin-removal guard, a genuinely
/// different governance model this single-admin helper cannot express, so
/// it keeps its own `DataKey::Admin(Address)` + `DataKey::AdminList`
/// implementation rather than being forced onto this function (Issue #77).
pub fn is_admin(env: &soroban_sdk::Env, caller: &soroban_sdk::Address) -> bool {
    if let Some(admin) = env
        .storage()
        .instance()
        .get::<_, soroban_sdk::Address>(&StorageKey::Admin)
    {
        admin == *caller
    } else {
        false
    }
}

/// A recovery deadline captured at the moment a record entered a waiting
/// state, so later changes to the governing timing configuration do not
/// retroactively move the deadline of records already waiting (Issue #828).
///
/// Policy: timing configuration changes (holdback window, resolution limit)
/// affect **only new records**. Records already waiting keep the deadline
/// stored here. Storage compatibility: this is an additive `#[contracttype]`
/// written alongside the existing `holdback_started_at` / `disputed_at`
/// fields; records persisted before this type existed have no stored deadline
/// and fall back to deriving one from the current configuration.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoveryDeadline {
    /// Absolute ledger timestamp at which the waiting record becomes
    /// recoverable (holdback release or forced dispute resolution).
    pub deadline: u64,
}

/// Public mirror of the dispute contract's resolution verdict so the pending
/// resolution can be inspected across the contract boundary (Issue #831).
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum ResolutionVerdict {
    /// Refund the escrowed funds to the sender.
    RefundSender,
    /// Release the escrowed funds to the driver.
    PayDriver,
    /// Split the escrowed funds using the given basis points to the driver.
    Split(u32),
}

/// Read-only view of a pending high-value resolution awaiting a second
/// mediator approval (Issue #831). Returned as `None`/absent once the
/// resolution completes or is replaced.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingResolutionView {
    /// Proposed verdict awaiting a second approval.
    pub verdict: ResolutionVerdict,
    /// Split basis points when `verdict` is `ResolutionVerdict::Split`.
    pub split_bps: Option<u32>,
    /// First mediator that approved the proposed resolution.
    pub approver: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowRecord {
    pub delivery_id: u64,
    pub sender: Address,
    pub recipient: Address,
    pub driver: Address,
    pub token: Address,
    pub amount: i128,
    pub status: EscrowState,
    pub created_at: u64,
    pub expires_at: Option<u64>,
    pub disputed_by: Option<Address>,
    pub disputed_at: Option<u64>,
    /// Ledger timestamp at which the escrow entered `EscrowState::Holdback`
    /// via `mark_holdback_escrow`. `None` until then (and for escrows that
    /// never reach `Holdback`). Used by `release_expired_holdback` to permit
    /// a permissionless payout to the driver once the admin-configurable
    /// holdback window has elapsed, so a passive recipient can no longer
    /// strand driver funds indefinitely (Issue #192).
    pub holdback_started_at: Option<u64>,
    pub fleet_id: Option<u64>,
}

/// Lifecycle status for a driver profile.
///
/// `Active` is the initial state for every newly registered driver.
/// `Suspended` is set by an admin via `suspend_driver` and can be reversed
/// with `reinstate_driver`.  The profile record is **never deleted** — this
/// preserves audit history and prevents a suspended driver from re-registering
/// to reset their score (`register_driver` is idempotent and returns the
/// existing profile unchanged).
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum DriverStatus {
    /// Driver is registered and may participate in the protocol.
    Active,
    /// Driver has been administratively suspended; profile is preserved for
    /// audit purposes but the driver may not accept new assignments.
    Suspended,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverProfile {
    pub address: Address,
    pub deliveries_completed: u32,
    pub reputation_score: u32,
    pub registered_at: u64,
    pub kyc_verified: bool,
    /// Lifecycle status — `Active` on registration, `Suspended` after an
    /// admin call to `suspend_driver`, restorable via `reinstate_driver`.
    pub status: DriverStatus,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UserProfile {
    pub address: Address,
    pub registered_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CargoCategory {
    Documents,
    Electronics,
    Perishables,
    Clothing,
    General,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CargoDescriptor {
    pub weight_grams: u32,
    pub category: CargoCategory,
    pub fragile: bool,
}

impl CargoDescriptor {
    pub const MIN_WEIGHT_GRAMS: u32 = 1;
    pub const MAX_WEIGHT_GRAMS: u32 = 1_000_000;

    pub fn has_valid_weight(&self) -> bool {
        (Self::MIN_WEIGHT_GRAMS..=Self::MAX_WEIGHT_GRAMS).contains(&self.weight_grams)
    }
}

/// On-chain delivery metadata.
///
/// **Visibility:** every field of this struct is written to the contract's
/// persistent storage and is therefore publicly inspectable by anyone reading
/// the ledger (and by any indexer consuming emitted events). Nothing here is
/// confidential. Callers must store only non-sensitive references — for
/// example a coarse region code or an opaque off-chain record ID — and keep
/// detailed addresses, contact details, and precise locations in their own
/// off-chain systems.
///
/// **Deletion:** removing or deleting local application data does not erase
/// historical ledger data. Values written here (and the events that reference
/// them) remain part of the chain's history and cannot be retracted.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryMetadata {
    /// Not caller-authoritative: `delivery_contract` overwrites this with
    /// the internally generated `DeliveryId` on every create/update call,
    /// discarding whatever value the caller supplied. Kept as a field
    /// (rather than removed) so a `DeliveryMetadata` read back from storage
    /// is self-describing without a second lookup.
    pub delivery_id: u64,
    /// Publicly inspectable on-chain value. Store a non-sensitive reference
    /// (e.g. a region code or off-chain record ID), never a full street
    /// address or other confidential location detail.
    pub origin: String,
    /// Publicly inspectable on-chain value. Store a non-sensitive reference
    /// (e.g. a region code or off-chain record ID), never a full street
    /// address or other confidential location detail.
    pub destination: String,
    /// Publicly inspectable on-chain cargo summary. Keep detailed or
    /// identifying cargo information off chain and reference it by ID.
    pub cargo_description: CargoDescriptor,
    /// Publicly inspectable ledger timestamp of metadata creation. Persists
    /// in ledger history even if local application data is later deleted.
    pub created_at: u64,
    /// Publicly inspectable ledger timestamp for the estimated delivery.
    /// Persists in ledger history even if local application data is later
    /// deleted.
    pub estimated_delivery: u64,
}

#[cfg(test)]
mod test {
    use super::{
        delivery_key, escrow_key, events, CargoCategory, CargoDescriptor, DeliveryConfirmedEvent,
        DeliveryCreatedEvent, DeliveryDisputedEvent, DeliveryId, DeliveryMetadata, DeliveryRecord,
        DeliveryStatus, DriverAssignedEvent, DriverProfile, DriverStatus, EscrowFundedEvent,
        EscrowRecord, EscrowRefundedEvent, EscrowReleasedEvent, EscrowState, FaniLabError,
        ProtocolConfig, ReputationAwardedEvent, ReputationDecreasedEvent,
        ReputationIncreasedEvent, StorageKey, UserProfile,
    };
    use soroban_sdk::{contract, testutils::Address as _, Address, Env, String, Symbol};

    // `is_admin` is a free function reading instance storage, which SDK 27
    // only allows from within a contract's execution context — this minimal
    // contract exists solely to give these unit tests one to run inside via
    // `env.as_contract(...)`.
    #[contract]
    struct TestContract;

    #[test]
    fn is_admin_returns_false_before_init() {
        // Verify that is_admin returns false (not panics) when called before
        // the contract has been initialised — i.e. when StorageKey::Admin is
        // absent from instance storage.  This test pins the pre-init
        // behaviour so both escrow_contract and delivery_contract are
        // consistent (issue #68).
        let env = Env::default();
        let contract_id = env.register(TestContract, ());
        let caller = Address::generate(&env);
        // StorageKey::Admin was never written — is_admin must return false.
        let result = env.as_contract(&contract_id, || super::is_admin(&env, &caller));
        assert!(!result, "is_admin should return false when uninitialized");
    }

    #[test]
    fn is_admin_returns_true_for_matching_admin() {
        let env = Env::default();
        let contract_id = env.register(TestContract, ());
        let admin = Address::generate(&env);
        // Manually store the admin as the contract would during `init`.
        env.as_contract(&contract_id, || {
            env.storage().instance().set(&StorageKey::Admin, &admin);
        });
        assert!(env.as_contract(&contract_id, || super::is_admin(&env, &admin)));
    }

    #[test]
    fn is_admin_returns_false_for_non_admin() {
        let env = Env::default();
        let contract_id = env.register(TestContract, ());
        let admin = Address::generate(&env);
        let other = Address::generate(&env);
        env.as_contract(&contract_id, || {
            env.storage().instance().set(&StorageKey::Admin, &admin);
        });
        assert!(!env.as_contract(&contract_id, || super::is_admin(&env, &other)));
    }

    #[test]
    fn delivery_id_round_trips_u64_and_matches_partial_eq_contract() {
        let basic = DeliveryId::new(42);
        assert_eq!(basic, 42);
        assert_eq!(u64::from(basic), 42);

        for value in [0u64, 1, 42, u64::MAX] {
            let id = DeliveryId::new(value);

            assert_eq!(id.value(), value);
            assert_eq!(DeliveryId::from(value), id);
            assert_eq!(u64::from(id), value);
            assert_eq!(id, value);
            assert_eq!(value, id);
            assert_eq!(delivery_key(id), StorageKey::Delivery(id));
            assert_eq!(escrow_key(id), StorageKey::Escrow(id));
            assert_ne!(delivery_key(id), escrow_key(id));

            let other = DeliveryId::new(value.wrapping_add(1));
            assert_ne!(id, other);
            assert_ne!(other, id);
            assert_ne!(id, other.value());
            assert_ne!(other.value(), id);
        }
    }

    #[test]
    fn delivery_and_escrow_states_expose_expected_variants() {
        assert_eq!(DeliveryStatus::Pending, DeliveryStatus::Pending);
        assert_eq!(DeliveryStatus::Active, DeliveryStatus::Active);
        assert_eq!(DeliveryStatus::InTransit, DeliveryStatus::InTransit);
        assert_eq!(DeliveryStatus::Delivered, DeliveryStatus::Delivered);
        assert_eq!(DeliveryStatus::Disputed, DeliveryStatus::Disputed);
        assert_eq!(DeliveryStatus::Cancelled, DeliveryStatus::Cancelled);
        assert_eq!(DeliveryStatus::Resolved, DeliveryStatus::Resolved);

        assert_eq!(EscrowState::Locked, EscrowState::Locked);
        assert_eq!(EscrowState::Released, EscrowState::Released);
        assert_eq!(EscrowState::Refunded, EscrowState::Refunded);
        assert_eq!(EscrowState::Paused, EscrowState::Paused);
        assert_eq!(EscrowState::Split, EscrowState::Split);
    }

    #[test]
    fn storage_key_helpers_construct_expected_variants() {
        let delivery_id = DeliveryId::new(7);

        assert_eq!(delivery_key(delivery_id), StorageKey::Delivery(delivery_id));
        assert_eq!(escrow_key(delivery_id), StorageKey::Escrow(delivery_id));
    }

    #[test]
    fn unauthorized_has_expected_discriminant() {
        assert_eq!(FaniLabError::Unauthorized as u32, 1);
    }

    #[test]
    fn already_initialized_has_expected_discriminant() {
        assert_eq!(FaniLabError::AlreadyInitialized as u32, 2);
    }

    #[test]
    fn not_initialized_has_expected_discriminant() {
        assert_eq!(FaniLabError::NotInitialized as u32, 3);
    }

    #[test]
    fn delivery_not_found_has_expected_discriminant() {
        assert_eq!(FaniLabError::DeliveryNotFound as u32, 4);
    }

    #[test]
    fn invalid_state_has_expected_discriminant() {
        assert_eq!(FaniLabError::InvalidState as u32, 5);
    }

    #[test]
    fn insufficient_funds_has_expected_discriminant() {
        assert_eq!(FaniLabError::InsufficientFunds as u32, 6);
    }

    #[test]
    fn duplicate_delivery_has_expected_discriminant() {
        assert_eq!(FaniLabError::DuplicateDelivery as u32, 8);
    }

    #[test]
    fn provider_not_found_has_expected_discriminant() {
        assert_eq!(FaniLabError::ProviderNotFound as u32, 9);
    }

    #[test]
    fn timelock_not_elapsed_has_expected_discriminant() {
        assert_eq!(FaniLabError::TimelockNotElapsed as u32, 13);
    }

    #[test]
    fn delivery_created_event_preserves_fields() {
        let env = Env::default();
        let sender = Address::generate(&env);
        let event = DeliveryCreatedEvent {
            delivery_id: 1,
            sender: sender.clone(),
        };

        assert_eq!(event.delivery_id, 1);
        assert_eq!(event.sender, sender);
    }

    #[test]
    fn escrow_funded_event_preserves_fields() {
        let env = Env::default();
        let sender = Address::generate(&env);
        let token = Address::generate(&env);
        let event = EscrowFundedEvent {
            delivery_id: 2,
            sender: sender.clone(),
            token: token.clone(),
            amount: 250,
        };

        assert_eq!(event.delivery_id, 2);
        assert_eq!(event.sender, sender);
        assert_eq!(event.token, token);
        assert_eq!(event.amount, 250);
    }

    #[test]
    fn driver_assigned_event_preserves_fields() {
        let env = Env::default();
        let driver = Address::generate(&env);
        let event = DriverAssignedEvent {
            delivery_id: 3,
            driver: driver.clone(),
        };

        assert_eq!(event.delivery_id, 3);
        assert_eq!(event.driver, driver);
    }

    #[test]
    fn delivery_confirmed_event_preserves_fields() {
        let env = Env::default();
        let recipient = Address::generate(&env);
        let event = DeliveryConfirmedEvent {
            delivery_id: 4,
            recipient: recipient.clone(),
            timestamp: 12345,
        };

        assert_eq!(event.delivery_id, 4);
        assert_eq!(event.recipient, recipient);
        assert_eq!(event.timestamp, 12345);
    }

    #[test]
    fn escrow_released_event_preserves_fields() {
        let env = Env::default();
        let driver = Address::generate(&env);
        let event = EscrowReleasedEvent {
            delivery_id: 5,
            driver: driver.clone(),
            amount: 500,
            platform_fee: 10,
        };

        assert_eq!(event.delivery_id, 5);
        assert_eq!(event.driver, driver);
        assert_eq!(event.amount, 500);
        assert_eq!(event.platform_fee, 10);
    }

    #[test]
    fn delivery_disputed_event_preserves_fields() {
        let env = Env::default();
        let reporter = Address::generate(&env);
        let event = DeliveryDisputedEvent {
            delivery_id: 6,
            reporter: reporter.clone(),
            timestamp: 56789,
        };

        assert_eq!(event.delivery_id, 6);
        assert_eq!(event.reporter, reporter);
        assert_eq!(event.timestamp, 56789);
    }

    #[test]
    fn escrow_refunded_event_preserves_fields() {
        let env = Env::default();
        let sender = Address::generate(&env);
        let event = EscrowRefundedEvent {
            delivery_id: 7,
            sender: sender.clone(),
            amount: 700,
        };

        assert_eq!(event.delivery_id, 7);
        assert_eq!(event.sender, sender);
        assert_eq!(event.amount, 700);
    }

    #[test]
    fn reputation_increased_event_preserves_fields() {
        let env = Env::default();
        let driver = Address::generate(&env);
        let event = ReputationIncreasedEvent {
            driver: driver.clone(),
            delivery_id: 11,
            points: 10,
            applied_delta: 4,
            previous_score: 96,
            new_score: 100,
        };

        assert_eq!(event.driver, driver);
        assert_eq!(event.delivery_id, 11);
        assert_eq!(event.points, 10);
        assert_eq!(event.applied_delta, 4);
        assert_eq!(event.previous_score, 96);
        assert_eq!(event.new_score, 100);
        assert_eq!(
            event.previous_score as i64 + event.applied_delta as i64,
            event.new_score as i64
        );
    }

    #[test]
    fn reputation_decreased_event_preserves_fields() {
        let env = Env::default();
        let driver = Address::generate(&env);
        let event = ReputationDecreasedEvent {
            driver: driver.clone(),
            points: 25,
            applied_delta: -3,
            previous_score: 3,
            new_score: 0,
        };

        assert_eq!(event.driver, driver);
        assert_eq!(event.points, 25);
        assert_eq!(event.applied_delta, -3);
        assert_eq!(event.previous_score, 3);
        assert_eq!(event.new_score, 0);
        assert_eq!(
            event.previous_score as i64 + event.applied_delta as i64,
            event.new_score as i64
        );
    }

    #[test]
    fn reputation_awarded_event_preserves_fields() {
        let env = Env::default();
        let driver = Address::generate(&env);
        let event = ReputationAwardedEvent {
            driver: driver.clone(),
            points: 50,
            applied_delta: 0,
            previous_score: 100,
            new_score: 100,
        };

        assert_eq!(event.driver, driver);
        assert_eq!(event.points, 50);
        assert_eq!(event.applied_delta, 0);
        assert_eq!(event.previous_score, 100);
        assert_eq!(event.new_score, 100);
        assert_eq!(
            event.previous_score as i64 + event.applied_delta as i64,
            event.new_score as i64
        );
    }

    #[test]
    fn test_cargo_descriptor() {
        let _env = Env::default();
        let desc = CargoDescriptor {
            weight_grams: 500,
            category: CargoCategory::Electronics,
            fragile: true,
        };
        assert_eq!(desc.weight_grams, 500);
        assert!(desc.fragile);
        assert_eq!(desc.category, CargoCategory::Electronics);
    }

    #[test]
    fn cargo_descriptor_validates_weight_boundaries() {
        let descriptor = |weight_grams| CargoDescriptor {
            weight_grams,
            category: CargoCategory::General,
            fragile: false,
        };

        assert!(descriptor(CargoDescriptor::MIN_WEIGHT_GRAMS).has_valid_weight());
        assert!(descriptor(CargoDescriptor::MAX_WEIGHT_GRAMS).has_valid_weight());
        assert!(!descriptor(0).has_valid_weight());
        assert!(!descriptor(CargoDescriptor::MAX_WEIGHT_GRAMS + 1).has_valid_weight());
    }

    #[test]
    fn test_delivery_metadata() {
        let env = Env::default();
        let cargo = CargoDescriptor {
            weight_grams: 1000,
            category: CargoCategory::General,
            fragile: false,
        };
        let metadata = DeliveryMetadata {
            delivery_id: 1,
            origin: String::from_str(&env, "Location A"),
            destination: String::from_str(&env, "Location B"),
            cargo_description: cargo,
            created_at: 1000000,
            estimated_delivery: 2000000,
        };
        assert_eq!(metadata.delivery_id, 1);
        assert_eq!(metadata.created_at, 1000000);
        assert_eq!(metadata.cargo_description.weight_grams, 1000);
    }

    #[test]
    fn protocol_config_preserves_fields() {
        let env = Env::default();
        let token = Address::generate(&env);
        let config = ProtocolConfig {
            token: token.clone(),
            platform_fee_bps: 500,
            protocol_version: 1,
            slippage_tolerance_bps: 100,
        };

        assert_eq!(config.token, token);
        assert_eq!(config.platform_fee_bps, 500);
        assert_eq!(config.protocol_version, 1);
        assert_eq!(config.slippage_tolerance_bps, 100);
    }

    #[test]
    fn delivery_record_preserves_fields() {
        let env = Env::default();
        let delivery_id = DeliveryId::new(99);
        let sender = Address::generate(&env);
        let recipient = Address::generate(&env);
        let driver = Address::generate(&env);
        let cargo = CargoDescriptor {
            weight_grams: 2000,
            category: CargoCategory::Electronics,
            fragile: true,
        };
        let metadata = DeliveryMetadata {
            delivery_id: 99,
            origin: String::from_str(&env, "Origin"),
            destination: String::from_str(&env, "Destination"),
            cargo_description: cargo,
            created_at: 5000000,
            estimated_delivery: 6000000,
        };
        let record = DeliveryRecord {
            delivery_id,
            sender: sender.clone(),
            recipient: recipient.clone(),
            driver: Some(driver.clone()),
            status: DeliveryStatus::InTransit,
            metadata,
            created_at: 5000000,
            delivered_at: Some(5500000),
            transit_started_at: Some(5100000),
        };

        assert_eq!(record.delivery_id, delivery_id);
        assert_eq!(record.sender, sender);
        assert_eq!(record.recipient, recipient);
        assert_eq!(record.driver, Some(driver));
        assert_eq!(record.status, DeliveryStatus::InTransit);
        assert_eq!(record.created_at, 5000000);
        assert_eq!(record.delivered_at, Some(5500000));
        assert_eq!(record.transit_started_at, Some(5100000));
    }

    #[test]
    fn escrow_record_preserves_fields() {
        let env = Env::default();
        let sender = Address::generate(&env);
        let recipient = Address::generate(&env);
        let driver = Address::generate(&env);
        let token = Address::generate(&env);
        let disputed_by = Address::generate(&env);
        let record = EscrowRecord {
            delivery_id: 42,
            sender: sender.clone(),
            recipient: recipient.clone(),
            driver: driver.clone(),
            token: token.clone(),
            amount: 1000000,
            status: EscrowState::Locked,
            created_at: 7000000,
            expires_at: Some(8000000),
            disputed_by: Some(disputed_by.clone()),
            disputed_at: Some(7500000),
            holdback_started_at: Some(7200000),
            fleet_id: Some(42),
        };

        assert_eq!(record.delivery_id, 42);
        assert_eq!(record.sender, sender);
        assert_eq!(record.recipient, recipient);
        assert_eq!(record.driver, driver);
        assert_eq!(record.token, token);
        assert_eq!(record.amount, 1000000);
        assert_eq!(record.status, EscrowState::Locked);
        assert_eq!(record.created_at, 7000000);
        assert_eq!(record.expires_at, Some(8000000));
        assert_eq!(record.disputed_by, Some(disputed_by));
        assert_eq!(record.disputed_at, Some(7500000));
        assert_eq!(record.holdback_started_at, Some(7200000));
        assert_eq!(record.fleet_id, Some(42));
    }

    #[test]
    fn driver_profile_preserves_fields() {
        let env = Env::default();
        let address = Address::generate(&env);
        let profile = DriverProfile {
            address: address.clone(),
            deliveries_completed: 12,
            reputation_score: 85,
            registered_at: 1000000,
            kyc_verified: true,
            status: DriverStatus::Active,
        };

        assert_eq!(profile.address, address);
        assert_eq!(profile.deliveries_completed, 12);
        assert_eq!(profile.reputation_score, 85);
        assert_eq!(profile.registered_at, 1000000);
        assert!(profile.kyc_verified);
    }

    #[test]
    fn user_profile_preserves_fields() {
        let env = Env::default();
        let address = Address::generate(&env);
        let profile = UserProfile {
            address: address.clone(),
            registered_at: 2000000,
        };

        assert_eq!(profile.address, address);
        assert_eq!(profile.registered_at, 2000000);
    }

    /// Every exported event-topic const must produce the exact `Symbol` its
    /// helper function publishes. Indexers and off-chain tooling filter on the
    /// const strings, so const/function drift would silently break event
    /// subscriptions.
    #[test]
    fn event_topic_consts_match_helper_symbols() {
        let env = Env::default();
        macro_rules! check {
            ($($const_name:ident => $fn_name:ident,)*) => {
                $(
                    assert_eq!(
                        Symbol::new(&env, events::$const_name),
                        events::$fn_name(&env),
                        "event topic const {} drifted from helper {}",
                        stringify!($const_name),
                        stringify!($fn_name),
                    );
                )*
            };
        }
        check! {
            DELIVERY_CREATED => delivery_created,
            ESCROW_FUNDED => escrow_funded,
            DRIVER_ASSIGNED => driver_assigned,
            DELIVERY_CONFIRMED => delivery_confirmed,
            DELIVERY_METADATA_UPDATED => delivery_metadata_updated,
            ESCROW_RELEASED => escrow_released,
            DELIVERY_DISPUTED => delivery_disputed,
            ESCROW_REFUNDED => escrow_refunded,
            DISPUTE_RESOLVED => dispute_resolved,
            DELIVERY_CANCELLED => delivery_cancelled,
            DELIVERY_IN_TRANSIT => delivery_in_transit,
            FLEET_REGISTERED => fleet_registered,
            FLEET_TREASURY_UPDATED => fleet_treasury_updated,
            FLEET_TREASURY_CHANGE_PROPOSED => fleet_treasury_change_proposed,
            DRIVER_INVITED => driver_invited,
            INVITE_ACCEPTED => invite_accepted,
            DRIVER_REMOVED => driver_removed,
            PAYOUT_ROUTING_FALLBACK => payout_routing_fallback,
            FLEET_DEACTIVATED => fleet_deactivated,
            FLEET_REACTIVATED => fleet_reactivated,
            FLEET_OWNER_REASSIGNED => fleet_owner_reassigned,
            FLEET_TREASURY_FORCE_UPDATED => fleet_treasury_force_updated,
            FLEET_OWNER_REASSIGNMENT_CANCELLED => fleet_owner_reassignment_cancelled,
            DRIVER_INVITE_EXPIRED => driver_invite_expired,
            DRIVER_INVITE_REINVITED => driver_invite_reinvited,
            DISPUTE_RAISED => dispute_raised,
            EVIDENCE_ADDED => evidence_added,
            DISPUTE_RESOLVED_REFUND => dispute_resolved_refund,
            DISPUTE_RESOLVED_SPLIT => dispute_resolved_split,
            DISPUTE_RESOLVED_PAYOUT => dispute_resolved_payout,
            RESOLUTION_APPROVAL_REQUESTED => resolution_approval_requested,
            DRIVER_REGISTERED => driver_registered,
            DRIVER_SUSPENDED => driver_suspended,
            DRIVER_REINSTATED => driver_reinstated,
            USER_REGISTERED => user_registered,
            KYC_STATUS_UPDATED => kyc_status_updated,
            REPUTATION_INCREASED => reputation_increased,
            REPUTATION_DECREASED => reputation_decreased,
            REPUTATION_AWARDED => reputation_awarded,
            AUTHORIZED_CONTRACT_UPDATED => authorized_contract_updated,
            DELIVERY_CONTRACT_UPDATED => delivery_contract_updated,
            DISPUTE_CONTRACT_UPDATED => dispute_contract_updated,
            REPUTATION_CONFIG_UPDATED => reputation_config_updated,
            PROTOCOL_INITIALIZED => protocol_initialized,
            FEE_UPDATED => fee_updated,
            SLIPPAGE_TOLERANCE_UPDATED => slippage_tolerance_updated,
            SETTLEMENT_CONTRACT_PROPOSED => settlement_contract_proposed,
            SETTLEMENT_CONTRACT_UPDATED => settlement_contract_updated,
            DRIVER_PREFERENCE_UPDATED => driver_preference_updated,
            ESCROW_CONTRACT_UPDATED => escrow_contract_updated,
            ADMIN_TRANSFERRED => admin_transferred,
            PROTOCOL_PAUSE_STATUS_CHANGED => protocol_pause_status_changed,
            DELIVERY_CONTRACT_INITIALIZED => delivery_contract_initialized,
        }
    }
}
