#!/bin/bash

# Read-only inspection command for delivery_contract::get_escrow_contract (Issue #977).
#
# Reports the escrow_contract address this delivery_contract was initialised
# with (the peer the delivery contract cross-calls for escrow lifecycle
# actions). Fails with the contract's NotInitialized error when the delivery
# contract has not been initialized.

# Usage: ./scripts/inspection/delivery-get-escrow-contract.sh <network> <contract-address>
# Example:
#   ./scripts/inspection/delivery-get-escrow-contract.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

if [ "$#" -ne 2 ]; then
    inspection_usage_error ""
fi

NETWORK="$1"
CONTRACT_ID="$2"

inspection_require_cli

echo "🔎 delivery_contract::get_escrow_contract"
echo "Network: $NETWORK"
echo "Contract: $CONTRACT_ID"
echo ""
inspection_invoke "$NETWORK" "$CONTRACT_ID" get_escrow_contract
