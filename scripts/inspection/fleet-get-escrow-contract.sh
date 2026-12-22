#!/bin/bash

# Read-only inspection command for fleet_management_contract::get_escrow_contract (Issue #991).
#
# Calls `get_escrow_contract(env: Env) -> Option<Address>` on the given
# fleet_management contract and prints the configured escrow contract address
# (or "none" when unset) for terminal use. Pass --json to emit machine-readable
# JSON for automation. No transaction is signed or submitted.
#
# Usage:
#   ./scripts/inspection/fleet-get-escrow-contract.sh <network> <contract-address> [--json]
#
# Examples:
#   $ ./scripts/inspection/fleet-get-escrow-contract.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
#   network:         testnet
#   contract:        CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
#   escrow_contract: CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM
#
#   $ ./scripts/inspection/fleet-get-escrow-contract.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE --json
#   {"network":"testnet","contract":"CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE","function":"get_escrow_contract","escrow_contract":"CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM"}

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

usage() {
    cat <<EOF
Usage: $0 <network> <contract-address> [--json]

Read-only inspection of fleet_management_contract::get_escrow_contract(env: Env) -> Option<Address>.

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

inspection_invoke_capture "$INSPECT_NETWORK" "$INSPECT_CONTRACT_ID" get_escrow_contract

ESCROW_CONTRACT="$(inspection_parse_optional_address get_escrow_contract "$INSPECT_RAW")"

if [ "$INSPECT_JSON" = true ]; then
    if [ -n "$ESCROW_CONTRACT" ]; then
        jq -cn \
            --arg network "$INSPECT_NETWORK" \
            --arg contract "$INSPECT_CONTRACT_ID" \
            --arg escrow "$ESCROW_CONTRACT" \
            '{network: $network, contract: $contract, function: "get_escrow_contract", escrow_contract: $escrow}'
    else
        jq -cn \
            --arg network "$INSPECT_NETWORK" \
            --arg contract "$INSPECT_CONTRACT_ID" \
            '{network: $network, contract: $contract, function: "get_escrow_contract", escrow_contract: null}'
    fi
else
    printf 'network:         %s\n' "$INSPECT_NETWORK"
    printf 'contract:        %s\n' "$INSPECT_CONTRACT_ID"
    if [ -n "$ESCROW_CONTRACT" ]; then
        printf 'escrow_contract: %s\n' "$ESCROW_CONTRACT"
    else
        printf 'escrow_contract: none\n'
    fi
fi
