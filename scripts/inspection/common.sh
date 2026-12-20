#!/bin/bash

# Shared helpers for the read-only contract inspection commands.
#
# Every scripts/inspection/*.sh wrapper sources this file. Inspection commands
# are terminal-facing diagnostics: they invoke view (read-only) contract
# functions only and never sign transactions, so no --source identity is
# passed to `stellar contract invoke` and no state can be mutated.

# Print a usage error for a wrapper that takes <network> <contract-address>
# plus any extra positional arguments named in $1 (e.g. " <admin-address>").
inspection_usage_error() {
    local extra="${1:-}"
    echo "❌ Usage: $0 <network> <contract-address>${extra}" >&2
    exit 1
}

# Fail early with a clear message when the Stellar CLI is unavailable.
inspection_require_cli() {
    if ! command -v stellar &> /dev/null; then
        echo "❌ Stellar CLI ('stellar') not found in PATH." >&2
        echo "   Install it per docs/DEPLOYMENT.md, then re-run the inspection command." >&2
        exit 1
    fi
}

# Invoke a read-only contract function and print its return value.
# Usage: inspection_invoke <network> <contract-id> <function> [function args...]
inspection_invoke() {
    local network="$1"
    local contract_id="$2"
    local function="$3"
    shift 3
    stellar contract invoke \
        --id "$contract_id" \
        --network "$network" \
        -- "$function" "$@"
}
