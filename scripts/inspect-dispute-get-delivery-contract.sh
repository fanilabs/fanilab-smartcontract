#!/bin/bash

# FaniLab Smart Contracts - Inspect dispute_resolution_contract: get_delivery_contract
# Issue #979
#
# Usage: ./scripts/inspect-dispute-get-delivery-contract.sh <network> <contract_address>
#
# Calls get_delivery_contract (a read-only view) on the deployed
# dispute_resolution_contract and prints the returned Address to stdout.
# No signing key or on-chain state change is involved.
#
# Examples:
#   ./scripts/inspect-dispute-get-delivery-contract.sh testnet CAABC...
#   NETWORK=testnet ./scripts/inspect-dispute-get-delivery-contract.sh testnet CAABC...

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

echo "${BLUE}Calling get_delivery_contract on dispute_resolution_contract${NC}" >&2
echo "  Network:  $NETWORK" >&2
echo "  Contract: $CONTRACT_ADDRESS" >&2

RESULT=$(stellar contract invoke \
    --network "$NETWORK" \
    --id "$CONTRACT_ADDRESS" \
    -- \
    get_delivery_contract)

echo "${GREEN}delivery_contract address:${NC}" >&2
echo "$RESULT"
