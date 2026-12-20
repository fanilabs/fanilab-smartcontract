#!/bin/bash

# Read-only inspection command for escrow_contract::get_protocol_version (Issue #986).
#
# Calls `get_protocol_version(env: Env) -> u32` on the given escrow contract
# and prints the protocol version for terminal use. Pass --json to emit
# machine-readable JSON for automation. No transaction is signed or submitted.
#
# Usage:
#   ./scripts/inspection/escrow-get-protocol-version.sh <network> <contract-address> [--json]
#
# Examples:
#   $ ./scripts/inspection/escrow-get-protocol-version.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
#   network:          testnet
#   contract:         CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE
#   protocol_version: 1
#
#   $ ./scripts/inspection/escrow-get-protocol-version.sh testnet CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE --json
#   {"network":"testnet","contract":"CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE","function":"get_protocol_version","protocol_version":1}

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

usage() {
    cat <<EOF
Usage: $0 <network> <contract-address> [--json]

Read-only inspection of escrow_contract::get_protocol_version(env: Env) -> u32.

Arguments:
  <network>           Target network (testnet, mainnet, futurenet, local)
  <contract-address>  Deployed escrow_contract address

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

inspection_invoke_capture "$INSPECT_NETWORK" "$INSPECT_CONTRACT_ID" get_protocol_version

PROTOCOL_VERSION="$(printf '%s' "$INSPECT_RAW" | tr -d '[:space:]')"
if ! printf '%s' "$PROTOCOL_VERSION" | grep -Eq '^[0-9]+$'; then
    echo "❌ Unexpected get_protocol_version output: '$INSPECT_RAW'" >&2
    exit 1
fi

if [ "$INSPECT_JSON" = true ]; then
    jq -cn \
        --arg network "$INSPECT_NETWORK" \
        --arg contract "$INSPECT_CONTRACT_ID" \
        --argjson protocol_version "$PROTOCOL_VERSION" \
        '{network: $network, contract: $contract, function: "get_protocol_version", protocol_version: $protocol_version}'
else
    printf 'network:          %s\n' "$INSPECT_NETWORK"
    printf 'contract:         %s\n' "$INSPECT_CONTRACT_ID"
    printf 'protocol_version: %s\n' "$PROTOCOL_VERSION"
fi
