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
# Respects STELLAR_CLI override (default: stellar) so tests can stub the CLI.
inspection_require_cli() {
    local cli="${STELLAR_CLI:-stellar}"
    if ! command -v "$cli" &> /dev/null; then
        echo "❌ Stellar CLI ('$cli') not found in PATH." >&2
        echo "   Install it per docs/DEPLOYMENT.md, then re-run the inspection command." >&2
        exit 1
    fi
}

# Fail early with a clear message when jq is unavailable.
inspection_require_jq() {
    if ! command -v jq &> /dev/null; then
        echo "❌ jq not found in PATH. It is required to format/parse JSON output." >&2
        echo "   Install it from https://jqlang.github.io/jq/" >&2
        exit 1
    fi
}

# Validate <network> against the supported allowlist and reject path traversal.
inspection_validate_network() {
    local network="$1"
    local supported_networks=("testnet" "mainnet" "futurenet" "local")

    case "$network" in
        */*|*\\*|*..*)
            echo "❌ Invalid network name: '$network'" >&2
            echo "   Supported networks: ${supported_networks[*]}" >&2
            exit 1
            ;;
    esac

    local known=false
    for n in "${supported_networks[@]}"; do
        if [ "$n" = "$network" ]; then
            known=true
            break
        fi
    done

    if [ "$known" = false ]; then
        echo "❌ Unsupported network: '$network'" >&2
        echo "   Supported networks: ${supported_networks[*]}" >&2
        exit 1
    fi
}

# Parse common `<network> <contract-address> [--json] [-h|--help]` arguments.
# Sets INSPECT_NETWORK, INSPECT_CONTRACT_ID, and INSPECT_JSON in the caller scope.
inspection_parse_standard_args() {
    local usage_fn="$1"
    shift

    INSPECT_NETWORK=""
    INSPECT_CONTRACT_ID=""
    INSPECT_JSON=false
    local positional=()

    while [ $# -gt 0 ]; do
        case "$1" in
            --json)
                INSPECT_JSON=true
                shift
                ;;
            -h|--help)
                "$usage_fn"
                exit 0
                ;;
            -*)
                echo "❌ Unknown option: $1" >&2
                "$usage_fn" >&2
                exit 1
                ;;
            *)
                positional+=("$1")
                shift
                ;;
        esac
    done

    if [ "${#positional[@]}" -ne 2 ]; then
        "$usage_fn" >&2
        exit 1
    fi

    INSPECT_NETWORK="${positional[0]}"
    INSPECT_CONTRACT_ID="${positional[1]}"

    if [ -z "$INSPECT_NETWORK" ] || [ -z "$INSPECT_CONTRACT_ID" ]; then
        "$usage_fn" >&2
        exit 1
    fi

    case "$INSPECT_CONTRACT_ID" in
        *[[:space:]]*)
            echo "❌ Invalid contract address: '$INSPECT_CONTRACT_ID'" >&2
            exit 1
            ;;
    esac

    inspection_validate_network "$INSPECT_NETWORK"
}

# Invoke a read-only contract function and print its return value.
# Usage: inspection_invoke <network> <contract-id> <function> [function args...]
inspection_invoke() {
    local network="$1"
    local contract_id="$2"
    local function="$3"
    shift 3
    local cli="${STELLAR_CLI:-stellar}"
    "$cli" contract invoke \
        --id "$contract_id" \
        --network "$network" \
        -- "$function" "$@"
}

# Invoke a read-only contract function, capturing stdout in INSPECT_RAW and
# forwarding CLI stderr cleanly on RPC failure with a non-zero exit code.
inspection_invoke_capture() {
    local network="$1"
    local contract_id="$2"
    local function="$3"
    shift 3

    local err_file
    err_file="$(mktemp)"
    local cli="${STELLAR_CLI:-stellar}"

    local rc=0
    INSPECT_RAW="$("$cli" contract invoke \
        --id "$contract_id" \
        --network "$network" \
        -- "$function" "$@" 2>"$err_file")" || rc=$?

    if [ "$rc" -ne 0 ]; then
        echo "❌ Failed to invoke $function on $contract_id ($network)" >&2
        if [ -s "$err_file" ]; then
            cat "$err_file" >&2
        fi
        rm -f "$err_file"
        exit "$rc"
    fi
    rm -f "$err_file"
}

# Normalize an Option<Address> CLI result ("C..." / "null" / "none" / "")
# into either the validated address or an empty string for None.
inspection_parse_optional_address() {
    local function="$1"
    local raw="$2"
    local addr
    addr="$(printf '%s' "$raw" | tr -d '"' | tr -d '[:space:]')"

    if [ -z "$addr" ] || [ "$addr" = "null" ] || [ "$addr" = "none" ]; then
        printf ''
        return 0
    fi

    if ! printf '%s' "$addr" | grep -Eq '^[GC][A-Z2-7]{55}$'; then
        echo "❌ Unexpected $function output: '$raw'" >&2
        return 1
    fi

    printf '%s' "$addr"
}
