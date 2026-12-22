#!/bin/bash

# Read-only inspection command for delivery_contract::get_require_kyc (Issue #976).
#
# Reports whether the delivery contract currently requires KYC-verified
# drivers for assignment: `true` means assign_driver rejects unverified
# drivers, `false` means the gate is disabled.

# Usage: ./scripts/inspection/delivery-get-require-kyc.sh <network> <contract-address>
# Example:
#   ./scripts/inspection/delivery-get-require-kyc.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE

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

echo "🔎 delivery_contract::get_require_kyc"
echo "Network: $NETWORK"
echo "Contract: $CONTRACT_ID"
echo ""
inspection_invoke "$NETWORK" "$CONTRACT_ID" get_require_kyc
