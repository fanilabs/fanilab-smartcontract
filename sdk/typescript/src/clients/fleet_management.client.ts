/**
 * Typed SDK client for FleetManagementContract
 */

import { ContractInvokeOptions, DriverFleetStatus, FleetProfile, PendingTreasuryChange } from '../types/common.types';
import * as FleetManagementTypes from '../types/fleet_management.types';
import { ContractInvoker, address, u32, u64, vec } from './invoker';

/**
 * Maximum roster entries the contract returns for a single `get_fleet_roster`
 * call, mirroring `MAX_ROSTER_PAGE_SIZE` in fleet_management_contract. The
 * contract clamps any larger `limit`, so this is a client-side convenience
 * default for a single full-page read.
 */
const DEFAULT_ROSTER_PAGE_SIZE = 100;

/**
 * Explicitly decode the native `get_driver_fleet_status` result into a
 * `DriverFleetStatus`. Soroban returns enum variants as single-element tuples
 * (e.g. `['Pending']`, `['Active']`, `['Removed']`), so we normalize both the
 * tuple form and bare string form, and map unknown variants to `null`.
 */
function decodeDriverFleetStatus(value: unknown): DriverFleetStatus | null {
  if (value == null) {
    return null;
  }

  let raw: unknown = value;
  if (Array.isArray(raw)) {
    raw = raw.length > 0 ? raw[0] : null;
  }

  if (raw == null) {
    return null;
  }

  const name = String(raw);
  switch (name) {
    case 'Pending':
      return DriverFleetStatus.Pending;
    case 'Active':
      return DriverFleetStatus.Active;
    case 'Removed':
      return DriverFleetStatus.Removed;
    default:
      return null;
  }
}

export class FleetManagementClient {
  private readonly invoker: ContractInvoker;

  constructor(contractId: string, options: ContractInvokeOptions = {}) {
    this.invoker = new ContractInvoker(contractId, options);
  }

  async init(admin: string, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('init', [address(admin)], options);
  }

  async setIdentityContract(params: FleetManagementTypes.SetIdentityContractParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('set_identity_contract', [address(params.admin), address(params.identityContract)], options);
  }

  async confirmIdentityContract(options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('confirm_identity_contract', [], options);
  }

  /**
   * Return the configured identity_reputation_contract address, if any.
   * Returns `null` when no identity contract has been wired to this fleet contract yet.
   * Exposes the on-chain `get_identity_contract` read getter (Issue #486).
   */
  async getIdentityContract(options?: ContractInvokeOptions): Promise<string | null> {
    const result = await this.invoker.call('get_identity_contract', [], options);
    return result == null ? null : String(result);
  }

  async setEscrowContract(params: FleetManagementTypes.SetEscrowContractParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('set_escrow_contract', [address(params.admin), address(params.escrowContract)], options);
  }

  async confirmEscrowContract(options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('confirm_escrow_contract', [], options);
  }

  /**
   * Return the configured escrow_contract address, if any.
   * Returns `null` when no escrow contract has been wired to this fleet contract yet.
   * Exposes the on-chain `get_escrow_contract` read getter (Issue #486).
   */
  async getEscrowContract(options?: ContractInvokeOptions): Promise<string | null> {
    const result = await this.invoker.call('get_escrow_contract', [], options);
    return result == null ? null : String(result);
  }

  async registerFleet(params: FleetManagementTypes.RegisterFleetParams, options?: ContractInvokeOptions): Promise<bigint> {
    return BigInt(String(await this.invoker.call('register_fleet', [address(params.owner), address(params.treasury)], options)));
  }

  async getFleet(fleetId: bigint, options?: ContractInvokeOptions): Promise<FleetProfile> {
    return decodeFleet(await this.invoker.call('get_fleet', [u64(fleetId)], options));
  }

  /**
   * Non-panicking existence check for a fleet (Issue #837).
   *
   * Calls the on-chain `has_fleet` read getter, which requires no
   * authorization and performs no state mutation. Returns `false` for unknown
   * fleet IDs and `true` for both active and inactive existing fleets.
   *
   * Use this to distinguish an existing fleet with an empty roster from a
   * nonexistent fleet: `getFleetRoster` returns an empty list for both, while
   * `hasFleet` returns `true` only for the former.
   */
  async hasFleet(fleetId: bigint, options?: ContractInvokeOptions): Promise<boolean> {
    const result = await this.invoker.call('has_fleet', [u64(fleetId)], options);
    return Boolean(result);
  }

  async deactivateFleet(params: FleetManagementTypes.DeactivateFleetParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('deactivate_fleet', [address(params.caller), u64(params.fleetId)], options);
  }

  async reactivateFleet(params: FleetManagementTypes.ReactivateFleetParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('reactivate_fleet', [address(params.caller), u64(params.fleetId)], options);
  }

  async adminReassignFleetOwner(params: FleetManagementTypes.AdminReassignFleetOwnerParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('admin_reassign_fleet_owner', [address(params.admin), u64(params.fleetId), address(params.newOwner)], options);
  }

  async acceptFleetOwnerReassignment(fleetId: bigint, newOwner: string, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('accept_fleet_owner_reassignment', [address(newOwner), u64(fleetId)], options);
  }

  async cancelPendingOwnerReassignment(params: FleetManagementTypes.CancelPendingOwnerReassignmentParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('cancel_pending_owner_reassignment', [address(params.caller), u64(params.fleetId)], options);
  }

  async adminForceUpdateTreasury(params: FleetManagementTypes.AdminForceUpdateTreasuryParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('admin_force_update_treasury', [address(params.admin), u64(params.fleetId), address(params.newTreasury)], options);
  }

  async updateFleetTreasury(params: FleetManagementTypes.UpdateFleetTreasuryParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('update_fleet_treasury', [address(params.owner), u64(params.fleetId), address(params.treasury), vec((params.coSigners ?? []).map(address))], options);
  }

  async confirmFleetTreasuryUpdate(params: FleetManagementTypes.ConfirmFleetTreasuryUpdateParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('confirm_fleet_treasury_update', [u64(params.fleetId)], options);
  }

  async getPendingTreasuryUpdate(fleetId: bigint, options?: ContractInvokeOptions): Promise<PendingTreasuryChange | null> {
    const value = await this.invoker.call('get_pending_treasury_update', [u64(fleetId)], options);
    return value == null ? null : decodePendingTreasury(value);
  }

  async addDriverToFleet(params: FleetManagementTypes.AddDriverToFleetParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('add_driver_to_fleet', [address(params.caller), u64(params.fleetId), address(params.driver), vec((params.coSigners ?? []).map(address))], options);
  }

  async cancelInvite(params: FleetManagementTypes.CancelInviteParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('cancel_invite', [address(params.owner), u64(params.fleetId), address(params.driver), vec((params.coSigners ?? []).map(address))], options);
  }

  async acceptFleetInvite(params: FleetManagementTypes.AcceptFleetInviteParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('accept_fleet_invite', [u64(params.fleetId), address(params.driver)], options);
  }

  /**
   * Return the ledger timestamp at which a pending driver invitation expires,
   * or `null` when the driver has no pending invitation for the fleet.
   * Exposes the on-chain `get_driver_invite_expiry` read getter.
   */
  async getDriverInviteExpiry(fleetId: bigint, driver: string, options?: ContractInvokeOptions): Promise<bigint | null> {
    const result = await this.invoker.call('get_driver_invite_expiry', [u64(fleetId), address(driver)], options);
    return result == null ? null : BigInt(String(result));
  }

  async removeDriverFromFleet(params: FleetManagementTypes.RemoveDriverFromFleetParams, options?: ContractInvokeOptions): Promise<void> {
    await this.invoker.call('remove_driver_from_fleet', [u64(params.fleetId), address(params.caller), address(params.driver), vec((params.coSigners ?? []).map(address))], options);
  }

  async getPayoutAddress(driver: string, fleetId: bigint, options?: ContractInvokeOptions): Promise<string> {
    return String(await this.invoker.call('get_payout_address', [address(driver), u64(fleetId)], options));
  }

  async getDriverFleetStatus(fleetId: bigint, driver: string, options?: ContractInvokeOptions): Promise<DriverFleetStatus | null> {
    const result = await this.invoker.call('get_driver_fleet_status', [u64(fleetId), address(driver)], options);
    return decodeDriverFleetStatus(result);
  }

  /**
   * Read a page of a fleet's roster along with the roster generation that
   * page was produced from (Issue #836).
   *
   * Removing a driver swaps the last roster member into the vacated slot, so
   * paging while membership changes can miss or repeat drivers. Callers
   * enumerating multiple pages MUST compare `generation` across pages and,
   * when it changes, discard the pages read so far and restart enumeration
   * from `offset = 0`.
   *
   * Note that an empty `drivers` list is returned both for an existing fleet
   * with no drivers and for an unknown fleet; use `hasFleet` to tell them
   * apart.
   */
  async getFleetRoster(params: FleetManagementTypes.GetFleetRosterParams, options?: ContractInvokeOptions): Promise<FleetManagementTypes.FleetRosterPage> {
    const offset = params.offset ?? 0;
    const limit = params.limit ?? DEFAULT_ROSTER_PAGE_SIZE;
    const result = await this.invoker.call(
      'get_fleet_roster',
      [u64(params.fleetId), u32(offset), u32(limit)],
      options
    );
    return decodeRosterPage(result);
  }

  /**
   * Return the current roster generation for a fleet (Issue #836).
   *
   * The generation is incremented on every membership change. Compare it
   * across page reads and restart enumeration from `offset = 0` whenever it
   * changes.
   */
  async getRosterGeneration(fleetId: bigint, options?: ContractInvokeOptions): Promise<bigint> {
    const result = await this.invoker.call('get_roster_generation', [u64(fleetId)], options);
    return BigInt(String(result));
  }

  async configureSigners(params: FleetManagementTypes.ConfigureSignersParams, options?: ContractInvokeOptions): Promise<void> {
    const coSigners = params.coSigners || [];
    await this.invoker.call('configure_signers', [address(params.owner), u64(params.fleetId), vec(params.signers.map(address)), u32(params.threshold), vec(coSigners.map(address))], options);
  }

  async getFleetSigners(fleetId: bigint, options?: ContractInvokeOptions): Promise<{ signers: string[]; threshold: number }> {
    const result = await this.invoker.call('get_fleet_signers', [u64(fleetId)], options) as unknown[];
    const signers = (result[0] as unknown[]).map((value) => String(value));
    return { signers, threshold: Number(result[1]) };
  }
}

function decodeFleet(value: unknown): FleetProfile {
  const profile = value as Record<string, unknown>;
  return {
    fleetId: BigInt(String(profile.fleet_id)),
    owner: String(profile.owner),
    treasury: String(profile.treasury),
    totalActiveDrivers: Number(profile.total_active_drivers),
    signers: ((profile.signers as unknown[]) ?? []).map((value) => String(value)),
    signatureThreshold: Number(profile.signature_threshold),
    active: Boolean(profile.active),
  };
}

function decodePendingTreasury(value: unknown): PendingTreasuryChange {
  const change = value as Record<string, unknown>;
  return {
    treasury: String(change.treasury),
    activatesAt: BigInt(String(change.activates_at)),
  };
}

/**
 * Decode the `get_fleet_roster` result into a typed `FleetRosterPage`.
 *
 * Accepts both the tuple form `[drivers, generation]` returned by Soroban and
 * the object form `{ drivers, generation }`, normalizing the generation to a
 * `bigint` (defaulting to `0n` when absent).
 */
function decodeRosterPage(value: unknown): FleetManagementTypes.FleetRosterPage {
  if (Array.isArray(value)) {
    const drivers = ((value[0] as unknown[]) ?? []).map((entry) => String(entry));
    const generation = value.length > 1 && value[1] != null ? BigInt(String(value[1])) : 0n;
    return { drivers, generation };
  }

  const page = (value ?? {}) as Record<string, unknown>;
  const drivers = ((page.drivers as unknown[]) ?? []).map((entry) => String(entry));
  const generation = page.generation != null ? BigInt(String(page.generation)) : 0n;
  return { drivers, generation };
}
