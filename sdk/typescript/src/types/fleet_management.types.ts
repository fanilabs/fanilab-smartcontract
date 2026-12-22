import { DriverFleetStatus, FleetProfile, PendingTreasuryChange } from './common.types';

/**
 * Contract-specific error codes raised by
 * `fleet_management_contract::FleetError`. Distinct from the shared
 * `FaniLabError` codes in `common.types.ts`.
 */
export const FleetErrorCodes = {
  FleetNotFound: 4,
  DriverAlreadyInvited: 5,
  InviteNotFound: 6,
  DriverAlreadyActive: 7,
  NoPendingTreasuryChange: 8,
  FleetInactive: 10,
  InvalidConfiguration: 11,
  InternalStorageError: 12,
  DriverNotRegistered: 13,
  RosterFull: 14,
} as const;

export interface RegisterFleetParams {
  owner: string;
  treasury: string;
}

export interface SetIdentityContractParams {
  admin: string;
  identityContract: string;
}

export interface SetEscrowContractParams {
  admin: string;
  escrowContract: string;
}

export interface FleetIdParams {
  fleetId: bigint;
}

export interface DeactivateFleetParams {
  caller: string;
  fleetId: bigint;
}

export interface ReactivateFleetParams {
  caller: string;
  fleetId: bigint;
}

export interface AdminReassignFleetOwnerParams {
  admin: string;
  fleetId: bigint;
  newOwner: string;
}

export interface AdminForceUpdateTreasuryParams {
  admin: string;
  fleetId: bigint;
  newTreasury: string;
}

export interface UpdateFleetTreasuryParams {
  owner: string;
  fleetId: bigint;
  treasury: string;
  /** Additional signer authorizations needed to meet the fleet's signature_threshold beyond `owner` alone. Pass [] for a threshold-1 fleet. */
  coSigners?: string[];
}

export interface ConfirmFleetTreasuryUpdateParams {
  fleetId: bigint;
}

export interface AddDriverToFleetParams {
  caller: string;
  fleetId: bigint;
  driver: string;
  /** Additional signer authorizations needed to meet the fleet's signature_threshold beyond `caller` alone. Pass [] for a threshold-1 fleet. */
  coSigners?: string[];
}

export interface CancelInviteParams {
  owner: string;
  fleetId: bigint;
  driver: string;
  /** Additional signer authorizations needed to meet the fleet's signature_threshold beyond `owner` alone. Pass [] for a threshold-1 fleet. */
  coSigners?: string[];
}

export interface AcceptFleetInviteParams {
  fleetId: bigint;
  driver: string;
}

export interface RemoveDriverFromFleetParams {
  fleetId: bigint;
  caller: string;
  driver: string;
  /** Additional signer authorizations needed to meet the fleet's signature_threshold beyond `caller` alone. Pass [] (or omit) when the driver is removing themselves. */
  coSigners?: string[];
}

export interface ConfigureSignersParams {
  owner: string;
  fleetId: bigint;
  signers: string[];
  threshold: number;
  coSigners?: string[];
}

export { DriverFleetStatus, FleetProfile, PendingTreasuryChange };

export interface GetFleetRosterParams {
  fleetId: bigint;
  /** Roster index to start reading from. Defaults to 0. */
  offset?: number;
  /**
   * Maximum number of drivers to return. Defaults to
   * {@link DEFAULT_ROSTER_PAGE_SIZE} and is clamped by the contract to
   * {@link MAX_ROSTER_PAGE_SIZE}.
   */
  limit?: number;
}

/**
 * Parameters for querying the current roster generation of a fleet.
 */
export interface GetRosterGenerationParams {
  fleetId: bigint;
}

/**
 * A single page of a fleet's driver roster, tagged with the roster
 * generation it was read from.
 *
 * The contract increments `generation` on every membership change
 * (invite accepted, driver removed, etc.). Because removal swaps the last
 * roster member into the vacated slot, indices are not stable across
 * membership changes. Clients paging through a roster MUST compare the
 * `generation` of each page against the first page's generation and
 * restart enumeration from `offset = 0` whenever it changes.
 */
export interface RosterPage {
  /** Monotonically increasing roster generation at the time of the read. */
  generation: number;
  /** Driver addresses in this page, in roster index order. */
  drivers: string[];
}

/**
 * Result of the `has_fleet` existence query.
 *
 * `has_fleet` never panics and requires no authorization. It returns
 * `false` for unknown fleet IDs and `true` for both active and inactive
 * existing fleets. Use it to distinguish an existing fleet with an empty
 * roster from a nonexistent fleet, since `get_fleet_roster` returns an
 * empty list in both cases.
 */
export type HasFleetResult = boolean;
