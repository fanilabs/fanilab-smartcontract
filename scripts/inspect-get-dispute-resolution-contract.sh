#!/bin/bash

# FaniLab Smart Contracts - Inspect get_dispute_resolution_contract
# Issue #973: read-only delivery inspection for get_dispute_resolution_contract
#
# Usage:
#   ./scripts/inspect-get-dispute-resolution-contract.sh <network> <contract_address>
#
# Arguments:
#   network           Stellar network to query (e.g. testnet, mainnet, futurenet)
#   contract_address  Bech32m contract address of the delivery contract to inspect
#
# Examples:
#   ./scripts/inspect-get-dispute-resolution-contract.sh testnet CABC...XYZ
#   ./scripts/inspect-get-dispute-resolution-contract.sh mainnet CDEF...UVW
#
# The command is read-only (no --source / no transaction signing required).
# It prints the configured dispute resolution contract address stored in the
# delivery contract, or an empty result if none has been set yet.

set -euo pipefail

NETWORK="${1:-}"
CONTRACT_ADDRESS="${2:-}"

if [ -z "$NETWORK" ] || [ -z "$CONTRACT_ADDRESS" ]; then
    echo "❌ Usage: $0 <network> <contract_address>" >&2
    echo "" >&2
    echo "  network          Stellar network (testnet, mainnet, futurenet)" >&2
    echo "  contract_address Bech32m address of the delivery contract" >&2
    exit 1
fi

echo "🔍 Inspecting delivery contract: get_dispute_resolution_contract"
echo "=================================================="
echo "  Network:  $NETWORK"
echo "  Contract: $CONTRACT_ADDRESS"
echo ""

stellar contract invoke \
    --id "$CONTRACT_ADDRESS" \
    --network "$NETWORK" \
    -- get_dispute_resolution_contract
