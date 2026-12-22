#!/bin/bash

# FaniLab Smart Contracts - Inspect dispute_resolution_contract: get_pending_escrow_contract
# Issue #982
#
# Usage: ./scripts/inspect-dispute-get-pending-escrow-contract.sh <network> <contract_address>
#
# Calls get_pending_escrow_contract (a read-only view) on the deployed
# dispute_resolution_contract and prints the returned Option<PendingPeerContractChange>
# to stdout. Returns null (the Soroban void/null ScVal) when no pending change
# is in progress, or the pending struct when a change is queued for confirmation.
# No signing key or on-chain state change is involved.
#
# Examples:
#   ./scripts/inspect-dispute-get-pending-escrow-contract.sh testnet CAABC...
#   NETWORK=testnet ./scripts/inspect-dispute-get-pending-escrow-contract.sh testnet CAABC...

set -e

NETWORK="${1:-}"
CONTRACT_ADDRESS="${2:-}"

# Colors
GREEN='\033[0;32m'
RED='\033[0;31m'
BLUE='\033[0;34m'
NC='\033[0m'

if [ -z "$NETWORK" ] || [ -z "$CONTRACT_ADDRESS" ]; then
    echo "${RED}❌ Usage: $0 <network> <contract_address>${NC}" >&2
    echo "   Example: $0 testnet CAABC..." >&2
    exit 1
fi

SUPPORTED_NETWORKS=("testnet" "mainnet" "futurenet" "local")
NETWORK_KNOWN=false
for n in "${SUPPORTED_NETWORKS[@]}"; do
    if [ "$n" = "$NETWORK" ]; then
        NETWORK_KNOWN=true
        break
    fi
done

if [ "$NETWORK_KNOWN" = false ]; then
    echo "${RED}❌ Unsupported network: '$NETWORK'${NC}" >&2
    echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
    exit 1
fi

if ! command -v stellar &> /dev/null; then
    echo "${RED}❌ Stellar CLI not found. Install it with: cargo install --locked stellar-cli${NC}" >&2
    exit 1
fi

echo "${BLUE}Calling get_pending_escrow_contract on dispute_resolution_contract${NC}" >&2
echo "  Network:  $NETWORK" >&2
echo "  Contract: $CONTRACT_ADDRESS" >&2

RESULT=$(stellar contract invoke \
    --network "$NETWORK" \
    --id "$CONTRACT_ADDRESS" \
    -- \
    get_pending_escrow_contract)

echo "${GREEN}pending_escrow_contract:${NC}" >&2
echo "$RESULT"
