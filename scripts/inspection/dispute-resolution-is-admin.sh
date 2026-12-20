#!/bin/bash

# Read-only inspection command for dispute_resolution_contract::is_admin (Issue #978).
#
# Reports whether the given address currently holds an admin role in the
# dispute_resolution_contract (`true` / `false`). Useful when auditing which
# identities can pass the admin gates on the contract's admin mutations.

# Usage: ./scripts/inspection/dispute-resolution-is-admin.sh <network> <contract-address> <admin-address>
# Example:
#   ./scripts/inspection/dispute-resolution-is-admin.sh testnet CALP2KTRQ5NTDDM7SC7QMJEVTYXTQS2ZC5LQVN6VCB5HDSPBWEUBXYXH GAOS23MG6Y4V7IGWGY5YIEZPC54WHFGGJLJHSTQOQLKE3GMFO34TNXRY

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

if [ "$#" -ne 3 ]; then
    inspection_usage_error " <admin-address>"
fi

NETWORK="$1"
CONTRACT_ID="$2"
ADMIN_ADDRESS="$3"

inspection_require_cli

echo "🔎 dispute_resolution_contract::is_admin"
echo "Network: $NETWORK"
echo "Contract: $CONTRACT_ID"
echo "Admin candidate: $ADMIN_ADDRESS"
echo ""
inspection_invoke "$NETWORK" "$CONTRACT_ID" is_admin --admin "$ADMIN_ADDRESS"
