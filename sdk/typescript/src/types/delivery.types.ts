/**
 * Type definitions for delivery contract functions
 */

import { DeliveryStatus, DriverStatus, EscrowStatus } from './common.types';

export { DeliveryStatus };

/**
 * Error codes emitted by the Rust `delivery_contract` as contract panics.
 * Maps directly to the `DeliveryError` `#[contracterror]` enum (repr u32).
 * Use these constants to programmatically identify specific protocol errors
 * rather than hard-coding raw integer values.
 *
 * @example
 * ```ts
 * try {
 *   await deliveryClient.assignDriver(params);
 * } catch (err) {
 *   if (extractErrorCode(err) === DeliveryErrorCode.InvalidDriver) {
 *     // handle invalid driver
 *   }
 * }
 * ```
 */
export enum DeliveryErrorCode {
  /** The requested state transition is not permitted by the delivery state machine. */
  InvalidState = 1,
  /** Delivery metadata failed validation (empty origin/destination, invalid weight, etc.). */
  InvalidMetadata = 2,
  /** A batch operation exceeded the maximum allowed batch size. */
  BatchTooLarge = 3,
  /** The driver address is the same as the sender or recipient, which is never valid. */
  InvalidDriver = 4,
  /** Sender and recipient must be different parties. */
  InvalidParties = 5,
  /**
   * The escrow securing this delivery is absent or not in the `Locked` state
   * at a point where a funded escrow is a precondition (e.g. `mark_in_transit`).
   */
  EscrowNotLocked = 6,
}

/**
 * Contract-specific error codes raised by `delivery_contract::DeliveryError`.
 * Distinct from the shared `FaniLabError` codes in `common.types.ts`.
 */
export const DeliveryErrorCodes = {
  InvalidMetadata: 2,
  BatchTooLarge: 3,
  InvalidDriver: 4,
  InvalidParties: 5,
  EscrowNotLocked: 6,
  NoPendingContractChange: 7,
  ContractChangeTimelockNotElapsed: 8,
} as const;

export interface CreateDeliveryParams {
  sender: string;
  recipient: string;
  deliveryId: bigint;
  metadata: DeliveryMetadata;
}

export enum CargoCategory {
  Documents = 'Documents',
  Electronics = 'Electronics',
  Perishables = 'Perishables',
  Clothing = 'Clothing',
  General = 'General',
}

export interface CargoDescriptor {
  weightGrams: number;
  category: CargoCategory;
  fragile: boolean;
}

/**
 * Delivery metadata written to persistent contract storage.
 *
 * **Visibility:** `pickupLocation`, `dropoffLocation`, `cargoDescription`, and
 * the timestamps (`createdAt`, `estimatedDelivery`) are written on chain and
 * are publicly readable by anyone inspecting ledger state or contract events.
 * They must not be treated as confidential application fields.
 *
 * **Off-chain references:** Prefer non-sensitive references (e.g. a pickup
 * zone code, a hashed location id, or an opaque reference resolved by your
 * own backend) and keep detailed addresses, contact details, and precise
 * coordinates off chain.
 *
 * **Immutability:** Contract storage is append-only from the perspective of
 * your application. Deleting local application data (databases, caches, or
 * off-chain records) does not erase historical ledger data; previously
 * written metadata remains readable on chain.
 *
 * @example
 * ```ts
 * const metadata: DeliveryMetadata = {
 *   pickupLocation: 'ZONE-A-HUB-01',      // non-sensitive reference
 *   dropoffLocation: 'ZONE-B-HUB-07',     // non-sensitive reference
 *   cargoDescription: {
 *     weightGrams: 1200,
 *     category: CargoCategory.Electronics,
 *     fragile: true,
 *   },
 *   createdAt: Math.floor(Date.now() / 1000),
 *   estimatedDelivery: Math.floor(Date.now() / 1000) + 3600,
 * };
 * // Full street addresses stay off chain and are resolved by the app.
 * ```
 */
export interface DeliveryMetadata {
  /** On-chain, publicly readable. Use a non-sensitive reference, not a full address. */
  pickupLocation: string;
  /** On-chain, publicly readable. Use a non-sensitive reference, not a full address. */
  dropoffLocation: string;
  /** On-chain, publicly readable cargo summary (weight, category, fragility). */
  cargoDescription?: CargoDescriptor;
  deliveryId?: bigint;
  /** On-chain, publicly readable Unix timestamp (seconds). */
  createdAt?: number;
  /** On-chain, publicly readable Unix timestamp (seconds). */
  estimatedDelivery?: number;
  /** @deprecated Use estimatedDelivery, which is an absolute Unix timestamp. */
  estimatedDistance?: number;
  /** Legacy application-only metadata; it is not stored by the contract. */
  items?: string;
  /** Legacy application-only metadata; it is not stored by the contract. */
  notes?: string;
}

export interface CreateDeliveriesBatchParams {
  sender: string;
  recipient: string;
  deliveries: Array<{
    deliveryId: bigint;
    metadata: DeliveryMetadata;
  }>;
}

export interface AssignDriverParams {
  caller: string;
  deliveryId: bigint;
  driver: string;
}

export interface ConfirmDeliveryParams {
  caller: string;
  deliveryId: bigint;
}

export interface CancelDeliveryParams {
  caller: string;
  deliveryId: bigint;
}

export interface MarkInTransitParams {
  caller: string;
  deliveryId: bigint;
}

export interface UpdateDeliveryMetadataParams {
  sender: string;
  deliveryId: bigint;
  metadata: DeliveryMetadata;
}

export interface GetDeliveryParams {
  deliveryId: bigint;
}

export interface DeliveryRecord {
  deliveryId: bigint;
  sender: string;
  recipient: string;
  driver?: string;
  status: DeliveryStatus;
  metadata: DeliveryMetadata;
  createdAt: number;
  deliveredAt?: number;
  transitStartedAt?: number;
}

export interface DeliveryDriverProfile {
  address: string;
  deliveriesCompleted: number;
  reputationScore: number;
  registeredAt: number;
  kycVerified: boolean;
  status: DriverStatus;
}

export interface DeliveryPage {
  items: DeliveryRecord[];
  total: bigint;
}

export interface DeliveryEscrowState {
  deliveryId: bigint;
  sender: string;
  recipient: string;
  driver: string;
  token: string;
  amount: bigint;
  status: EscrowStatus;
  createdAt: number;
  expiresAt?: number;
  disputedBy?: string;
  disputedAt?: number;
  holdbackStartedAt?: number;
  fleetId?: bigint;
}

export interface CombinedDeliveryState {
  delivery: DeliveryRecord;
  escrow?: DeliveryEscrowState;
  isSynchronized: boolean;
}

export interface DeliveryCreatedEvent {
  deliveryId: bigint;
  sender: string;
}

export interface DriverAssignedEvent {
  deliveryId: bigint;
  driver: string;
}

export interface DeliveryConfirmedEvent {
  deliveryId: bigint;
  recipient: string;
  timestamp: number;
}

export interface DeliveryInTransitEvent {
  deliveryId: bigint;
  driver: string;
  timestamp: number;
}

export interface DeliveryCancelledEvent {
  deliveryId: bigint;
  reason?: string;
  timestamp: number;
}
