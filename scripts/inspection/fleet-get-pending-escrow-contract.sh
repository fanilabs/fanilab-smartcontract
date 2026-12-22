#!/bin/bash

# Read-only inspection command for fleet_management_contract::get_pending_escrow_contract (Issue #990).
#
# Calls `get_pending_escrow_contract(env: Env) -> Option<PendingContractAddress>`
# on the given fleet_management contract and prints the pending escrow contract
# change (or "none" when unset) for terminal use. Pass --json to emit
# machine-readable JSON for automation. No transaction is signed or submitted.
#
# Usage:
#   ./scripts/inspection/fleet-get-pending-escrow-contract.sh <network> <contract-address> [--json]
#
# Examples:
#   $ ./scripts/inspection/fleet-get-pending-escrow-contract.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
#   network:                 testnet
#   contract:                CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
#   pending_escrow_contract:
#     address:      CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM
#     proposed_by:  GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF
#     activates_at: 1700000000
#
#   $ ./scripts/inspection/fleet-get-pending-escrow-contract.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE --json
#   {"network":"testnet","contract":"CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE","function":"get_pending_escrow_contract","pending_escrow_contract":{"address":"CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM","proposed_by":"GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF","activates_at":1700000000}}

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

usage() {
    cat <<EOF
Usage: $0 <network> <contract-address> [--json]

Read-only inspection of fleet_management_contract::get_pending_escrow_contract(env: Env) -> Option<PendingContractAddress>.

Arguments:
  <network>           Target network (testnet, mainnet, futurenet, local)
  <contract-address>  Deployed fleet_management_contract address

Options:
  --json              Emit machine-readable JSON output
  -h, --help          Show this help message

Example:
  $0 testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
  $0 testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE --json
EOF
}

inspection_parse_standard_args usage "$@"
inspection_require_cli
inspection_require_jq

inspection_invoke_capture "$INSPECT_NETWORK" "$INSPECT_CONTRACT_ID" get_pending_escrow_contract

TRIMMED="$(printf '%s' "$INSPECT_RAW" | tr -d '[:space:]')"
if [ -z "$TRIMMED" ] || [ "$TRIMMED" = "null" ] || [ "$TRIMMED" = "none" ]; then
    if [ "$INSPECT_JSON" = true ]; then
        jq -cn \
            --arg network "$INSPECT_NETWORK" \
            --arg contract "$INSPECT_CONTRACT_ID" \
            '{network: $network, contract: $contract, function: "get_pending_escrow_contract", pending_escrow_contract: null}'
    else
        printf 'network:                 %s\n' "$INSPECT_NETWORK"
        printf 'contract:                %s\n' "$INSPECT_CONTRACT_ID"
        printf 'pending_escrow_contract: none\n'
    fi
    exit 0
fi

if ! printf '%s' "$INSPECT_RAW" | jq -e 'type == "object" and (.address | type == "string") and (.proposed_by | type == "string") and (.activates_at | type == "number")' >/dev/null 2>&1; then
    echo "❌ Unexpected get_pending_escrow_contract output: '$INSPECT_RAW'" >&2
    exit 1
fi

if [ "$INSPECT_JSON" = true ]; then
    jq -cn \
        --arg network "$INSPECT_NETWORK" \
        --arg contract "$INSPECT_CONTRACT_ID" \
        --argjson pending "$INSPECT_RAW" \
        '{network: $network, contract: $contract, function: "get_pending_escrow_contract", pending_escrow_contract: $pending}'
else
    PENDING_ADDRESS="$(printf '%s' "$INSPECT_RAW" | jq -r '.address')"
    PENDING_PROPOSED_BY="$(printf '%s' "$INSPECT_RAW" | jq -r '.proposed_by')"
    PENDING_ACTIVATES_AT="$(printf '%s' "$INSPECT_RAW" | jq -r '.activates_at')"
    printf 'network:                 %s\n' "$INSPECT_NETWORK"
    printf 'contract:                %s\n' "$INSPECT_CONTRACT_ID"
    printf 'pending_escrow_contract:\n'
    printf '  address:      %s\n' "$PENDING_ADDRESS"
    printf '  proposed_by:  %s\n' "$PENDING_PROPOSED_BY"
    printf '  activates_at: %s\n' "$PENDING_ACTIVATES_AT"
fi
