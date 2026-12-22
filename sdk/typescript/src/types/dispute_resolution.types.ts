import { DisputeCase, DisputeStatus } from './common.types';

export interface InitParams {
  admin: string;
  deliveryContract: string;
  escrowContract: string;
  disputeTimeLimit: bigint;
  disputeResolutionLimit: bigint;
}

export interface AddAdminParams {
  caller: string;
  newAdmin: string;
}

export interface AcceptAdminParams {
  newAdmin: string;
}

export interface RemoveAdminParams {
  caller: string;
  oldAdmin: string;
}

export interface SetIdentityReputationContractParams {
  caller: string;
  reputationContract: string;
}

export interface SetDisputeReputationPenaltyParams {
  caller: string;
  penalty: number;
}

export interface SetDisputeResolutionLimitParams {
  caller: string;
  newLimit: bigint;
}

export interface UpdateDisputeTimeLimitParams {
  caller: string;
  newLimit: bigint;
}

export interface RaiseDisputeParams {
  caller: string;
  deliveryId: bigint;
}

export interface AddEvidenceHashParams {
  caller: string;
  deliveryId: bigint;
  /**
   * 32-byte evidence digest encoded as hexadecimal text (64 hex characters,
   * optionally `0x`-prefixed), matching the contract's `BytesN<32>` argument.
   *
   * Interoperability: independent parties should derive this digest using the
   * versioned evidence-byte and hashing convention documented in
   * `docs/protocol/delivery-protocol.md` (evidence hashing section), which
   * specifies canonical byte encoding, the hash algorithm, and a reproducible
   * fixture with expected bytes and digest. Callers that do not follow that
   * convention may instead treat the value as an opaque caller-chosen digest;
   * the contract only stores and compares the 32 bytes and does not interpret
   * them.
   *
   * Off-chain data: only this digest is recorded on chain. The evidence
   * document itself (files, images, messages, metadata, and any other
   * supporting material) remains off chain and must be retained and shared by
   * the parties out of band.
   */
  evidenceHash: string;
}

export interface ResolveDisputeRefundSenderParams {
  caller: string;
  deliveryId: bigint;
}

export interface ResolveDisputeSplitFundsParams {
  caller: string;
  deliveryId: bigint;
  senderShareBps: number;
}

export interface ResolveDisputePayDriverParams {
  caller: string;
  deliveryId: bigint;
}

export interface ForceResolveDisputeParams {
  caller: string;
  deliveryId: bigint;
}

export { DisputeCase, DisputeStatus };