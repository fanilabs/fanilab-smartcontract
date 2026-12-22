#!/bin/bash

# Read-only inspection command for dispute_resolution_contract::get_pending_delivery_contract (Issue #981).
#
# Reports the timelocked delivery-contract change awaiting confirmation in the
# dispute_resolution_contract: the proposed address, its proposer, and the
# activation timestamp. Prints the empty/none representation when no change
# is pending.

# Usage: ./scripts/inspection/dispute-resolution-get-pending-delivery-contract.sh <network> <contract-address>
# Example:
#   ./scripts/inspection/dispute-resolution-get-pending-delivery-contract.sh testnet CALP2KTRQ5NTDDM7SC7QMJEVTYXTQS2ZC5LQVN6VCB5HDSPBWEUBXYXH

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

echo "🔎 dispute_resolution_contract::get_pending_delivery_contract"
echo "Network: $NETWORK"
echo "Contract: $CONTRACT_ID"
echo ""
inspection_invoke "$NETWORK" "$CONTRACT_ID" get_pending_delivery_contract
