#!/bin/bash

# FaniLab Smart Contracts - Single Contract Deployment Script
# Usage: ./deploy-contract.sh <contract_name> [network] [--config <path>] [--confirm-mainnet]
#
# Configuration file precedence (highest to lowest):
#   1. --config <path> CLI flag
#   2. CONFIG_FILE environment variable
#   3. Default repository .env at the project root
#
# Mainnet safety: deploying to mainnet requires the explicit --confirm-mainnet
# flag. Without it the script aborts before any signed transaction is built.
#
INSPECT_DELIVERY=false
INSPECT_SLIPPAGE=false
INSPECT_ESCROW=false
INSPECT_FLEET=false
INSPECT_JSON=false
JSON_OUTPUT=false

set -e

CONFIG_FILE=""
CONFIRM_MAINNET=false
WASM_DIR=""
WASM_FILE=""
INSPECT_DELIVERY=false
INSPECT_SLIPPAGE=false
INSPECT_JSON=false
INSPECT_ESCROW=false
INSPECT_FLEET=false
JSON_OUTPUT=false
ARGS=()
while [ $# -gt 0 ]; do
    case "$1" in
        --config)
            if [ -z "${2:-}" ]; then
                echo "❌ --config requires a path argument" >&2
                exit 1
            fi
            CONFIG_FILE="$2"
            shift 2
            ;;
        --config=*)
            CONFIG_FILE="${1#--config=}"
            shift
            ;;
        --wasm-dir)
            if [ -z "${2:-}" ]; then
                echo "❌ --wasm-dir requires a path argument" >&2
                exit 1
            fi
            WASM_DIR="$2"
            shift 2
            ;;
        --wasm-dir=*)
            WASM_DIR="${1#--wasm-dir=}"
            shift
            ;;
        --wasm)
            if [ -z "${2:-}" ]; then
                echo "❌ --wasm requires a path argument" >&2
                exit 1
            fi
            WASM_FILE="$2"
            shift 2
            ;;
        --wasm=*)
            WASM_FILE="${1#--wasm=}"
            shift
            ;;
        --confirm-mainnet)
            CONFIRM_MAINNET=true
            shift
            ;;
        --inspect-delivery)
            INSPECT_DELIVERY=true
            shift
            ;;
        --inspect-slippage)
            INSPECT_SLIPPAGE=true
            shift
            ;;
        --inspect-escrow)
            INSPECT_ESCROW=true
            shift
            ;;
        --inspect-fleet)
            INSPECT_FLEET=true
            shift
            ;;
        --json)
            INSPECT_JSON=true
            JSON_OUTPUT=true
            shift
            ;;
        *)
            ARGS+=("$1")
            shift
            ;;
    esac
done

CONTRACT_NAME=${ARGS[0]:-}
NETWORK=${ARGS[1]:-testnet}
# Name of the Stellar CLI identity every deploy/initialize script signs with.
# Overridable, but the default must match the identity provisioned by
# .github/workflows/deploy-testnet.yml and documented in docs/DEPLOYMENT.md.
DEPLOYER_IDENTITY="${DEPLOYER_IDENTITY:-deployer}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
OUTPUT_FILE="$PROJECT_ROOT/contract-ids-$NETWORK.json"
# Incremental recovery journal: each successful deployment is appended here
# immediately so a mid-batch failure can be recovered on retry. The final
# manifest ($OUTPUT_FILE) is only written atomically once all contracts exist.
JOURNAL_FILE="$PROJECT_ROOT/.contract-ids-$NETWORK.journal"

# Resolve the configuration file: explicit flag > env var > default .env.
if [ -z "$CONFIG_FILE" ]; then
    CONFIG_FILE="${CONFIG_FILE_ENV:-}"
fi
if [ -z "$CONFIG_FILE" ]; then
    CONFIG_FILE="$PROJECT_ROOT/.env"
fi

if [ -f "$CONFIG_FILE" ]; then
    # shellcheck disable=SC1090
    set -a
    . "$CONFIG_FILE"
    set +a
fi

# Networks this script knows how to deploy to. The network argument is
# interpolated into the manifest path (contract-ids-$NETWORK.json) and passed
# to the Stellar CLI, so it must be validated against this allowlist before any
# path is constructed or any file is written.
SUPPORTED_NETWORKS=("testnet" "mainnet" "futurenet" "local")

# Minimum native (XLM) balance, in stroops, the deployer must hold before a
# deployment is attempted. Each contract deploy consumes fees + a storage
# reserve; this reserve is a conservative floor so a batch never starts on an
# underfunded account. Overridable via env for networks with different costs.
MIN_DEPLOYER_RESERVE_STROOPS="${MIN_DEPLOYER_RESERVE_STROOPS:-100000000}" # 10 XLM

# Colors for output
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

# Shared validation for read-only inspection modes: requires a supported
# network and a contract address, plus the stellar and jq CLIs.
validate_inspect_args() {
    local mode="$1"
    local inspect_network="$2"
    local inspect_contract="$3"

    if [ -z "$inspect_network" ] || [ -z "$inspect_contract" ]; then
        echo "${RED}❌ Usage: $0 $mode <network> <contract_address> [--json]${NC}" >&2
        echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
        exit 1
    fi

    case "$inspect_network" in
        */*|*\\*|*..*)
            echo "${RED}❌ Invalid network name: '$inspect_network'${NC}" >&2
            echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
            exit 1
            ;;
    esac

    local known=false
    for n in "${SUPPORTED_NETWORKS[@]}"; do
        if [ "$n" = "$inspect_network" ]; then
            known=true
            break
        fi
    done
    if [ "$known" = false ]; then
        echo "${RED}❌ Unsupported network: '$inspect_network'${NC}" >&2
        echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
        exit 1
    fi

    if ! command -v stellar &> /dev/null; then
        echo "${RED}❌ Stellar CLI not found. Please install it first.${NC}" >&2
        echo "   cargo install --locked stellar-cli" >&2
        exit 1
    fi

    if ! command -v jq &> /dev/null; then
        echo "${RED}❌ jq not found. It is required to parse contract output.${NC}" >&2
        echo "   Install it from https://jqlang.github.io/jq/" >&2
        exit 1
    fi
}

# Read-only escrow inspection mode. Calls `get_token(env: Env) -> Address`
# on the given escrow contract and prints the result. Never signs or submits a
# transaction. Requires a supported network and a contract address.
if [ "$INSPECT_ESCROW" = true ]; then
    INSPECT_NETWORK=${ARGS[0]:-}
    INSPECT_CONTRACT=${ARGS[1]:-}

    validate_inspect_args --inspect-escrow "$INSPECT_NETWORK" "$INSPECT_CONTRACT"

    # Read-only invocation of get_token(env: Env) -> Address.
    if ! INSPECT_RAW=$(stellar contract invoke \
        --id "$INSPECT_CONTRACT" \
        --network "$INSPECT_NETWORK" \
        -- get_token 2>&1); then
        echo "${RED}❌ Failed to call get_token on $INSPECT_CONTRACT ($INSPECT_NETWORK)${NC}" >&2
        echo "$INSPECT_RAW" >&2
        exit 1
    fi

    # The CLI prints the Address return value as a quoted Stellar address.
    ESCROW_TOKEN=$(printf '%s' "$INSPECT_RAW" | tr -d '"' | tr -d '[:space:]')
    if ! printf '%s' "$ESCROW_TOKEN" | grep -Eq '^[GC][A-Z2-7]{55}$'; then
        echo "${RED}❌ Unexpected get_token output: '$INSPECT_RAW'${NC}" >&2
        exit 1
    fi

    if [ "$JSON_OUTPUT" = true ]; then
        jq -n \
            --arg network "$INSPECT_NETWORK" \
            --arg contract "$INSPECT_CONTRACT" \
            --arg token "$ESCROW_TOKEN" \
            '{network: $network, contract: $contract, function: "get_token", token: $token}'
    else
        echo "Escrow token: $ESCROW_TOKEN"
    fi
    exit 0
fi

# Read-only fleet_management inspection mode. Calls
# `get_pending_identity_contract(env: Env) -> Option<PendingContractAddress>`
# on the given fleet_management contract and prints the result. Never signs or
# submits a transaction. Requires a supported network and a contract address.
if [ "$INSPECT_FLEET" = true ]; then
    INSPECT_NETWORK=${ARGS[0]:-}
    INSPECT_CONTRACT=${ARGS[1]:-}

    validate_inspect_args --inspect-fleet "$INSPECT_NETWORK" "$INSPECT_CONTRACT"

    # Read-only invocation of get_pending_identity_contract(env: Env) -> Option<PendingContractAddress>.
    if ! INSPECT_RAW=$(stellar contract invoke \
        --id "$INSPECT_CONTRACT" \
        --network "$INSPECT_NETWORK" \
        -- get_pending_identity_contract 2>&1); then
        echo "${RED}❌ Failed to call get_pending_identity_contract on $INSPECT_CONTRACT ($INSPECT_NETWORK)${NC}" >&2
        echo "$INSPECT_RAW" >&2
        exit 1
    fi

    # The CLI prints the Option<PendingContractAddress> return value as a quoted
    # Stellar address, or "null"/"none" when the option is unset.
    PENDING_IDENTITY=$(printf '%s' "$INSPECT_RAW" | tr -d '"' | tr -d '[:space:]')
    if [ -z "$PENDING_IDENTITY" ] || [ "$PENDING_IDENTITY" = "null" ] || [ "$PENDING_IDENTITY" = "none" ]; then
        PENDING_IDENTITY=""
    elif ! printf '%s' "$PENDING_IDENTITY" | grep -Eq '^[GC][A-Z2-7]{55}$'; then
        echo "${RED}❌ Unexpected get_pending_identity_contract output: '$INSPECT_RAW'${NC}" >&2
        exit 1
    fi

    if [ "$JSON_OUTPUT" = true ]; then
        if [ -n "$PENDING_IDENTITY" ]; then
            jq -n \
                --arg network "$INSPECT_NETWORK" \
                --arg contract "$INSPECT_CONTRACT" \
                --arg pending "$PENDING_IDENTITY" \
                '{network: $network, contract: $contract, function: "get_pending_identity_contract", pending_identity_contract: $pending}'
        else
            jq -n \
                --arg network "$INSPECT_NETWORK" \
                --arg contract "$INSPECT_CONTRACT" \
                '{network: $network, contract: $contract, function: "get_pending_identity_contract", pending_identity_contract: null}'
        fi
    else
        if [ -n "$PENDING_IDENTITY" ]; then
            echo "Pending identity contract: $PENDING_IDENTITY"
        else
            echo "Pending identity contract: none"
        fi
    fi
    exit 0
fi

# Read-only pending escrow inspection mode. Calls
# `get_pending_escrow_contract(env: Env) -> Option<PendingContractAddress>`
# on the given escrow contract and prints the result. Never signs or submits a
# transaction. Requires a supported network and a contract address.
if [ "$INSPECT_PENDING_ESCROW" = true ]; then
    INSPECT_NETWORK=${ARGS[0]:-}
    INSPECT_CONTRACT=${ARGS[1]:-}

    validate_inspect_args --inspect-pending-escrow "$INSPECT_NETWORK" "$INSPECT_CONTRACT"

    if ! INSPECT_RESULT=$(stellar contract invoke \
        --network "$INSPECT_NETWORK" \
        --id "$INSPECT_CONTRACT" \
        -- \
        get_pending_escrow_contract 2>&1); then
        echo "${RED}❌ Failed to call get_pending_escrow_contract on $INSPECT_CONTRACT ($INSPECT_NETWORK)${NC}" >&2
        echo "$INSPECT_RESULT" >&2
        exit 1
    fi

    if [ "$INSPECT_JSON" = true ]; then
        if command -v jq &> /dev/null; then
            printf '%s\n' "$INSPECT_RESULT" | jq -c '.' 2>/dev/null || printf '%s\n' "$INSPECT_RESULT"
        else
            printf '%s\n' "$INSPECT_RESULT"
        fi
    else
        echo "Pending escrow contract change:"
        printf '%s\n' "$INSPECT_RESULT"
    fi
    exit 0
fi

# Read-only slippage tolerance inspection mode. Calls get_slippage_tolerance on
# the escrow contract and prints the configured tolerance (basis points).
# Never signs or submits a transaction.
if [ "$INSPECT_SLIPPAGE" = true ]; then
    INSPECT_NETWORK=${ARGS[0]:-}
    INSPECT_CONTRACT=${ARGS[1]:-}

    if [ -z "$INSPECT_NETWORK" ] || [ -z "$INSPECT_CONTRACT" ]; then
        echo "${RED}❌ Usage: $0 --inspect-slippage <network> <contract_address> [--json]${NC}" >&2
        echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
        exit 1
    fi

    case "$INSPECT_NETWORK" in
        */*|*\\*|*..*)
            echo "${RED}❌ Invalid network name: '$INSPECT_NETWORK'${NC}" >&2
            exit 1
            ;;
    esac

    INSPECT_NETWORK_KNOWN=false
    for n in "${SUPPORTED_NETWORKS[@]}"; do
        if [ "$n" = "$INSPECT_NETWORK" ]; then
            INSPECT_NETWORK_KNOWN=true
            break
        fi
    done
    if [ "$INSPECT_NETWORK_KNOWN" = false ]; then
        echo "${RED}❌ Unsupported network: '$INSPECT_NETWORK'${NC}" >&2
        echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
        exit 1
    fi

    if ! command -v stellar &> /dev/null; then
        echo "${RED}❌ Stellar CLI not found. Please install it first.${NC}" >&2
        echo "   cargo install --locked stellar-cli" >&2
        exit 1
    fi

    if ! INSPECT_RESULT=$(stellar contract invoke \
        --network "$INSPECT_NETWORK" \
        --id "$INSPECT_CONTRACT" \
        -- \
        get_slippage_tolerance 2>&1); then
        echo "${RED}❌ Failed to call get_slippage_tolerance on $INSPECT_CONTRACT ($INSPECT_NETWORK)${NC}" >&2
        echo "$INSPECT_RESULT" >&2
        exit 1
    fi

    # The contract returns a u32; trim surrounding whitespace from CLI output.
    SLIPPAGE_VALUE=$(printf '%s' "$INSPECT_RESULT" | tr -d '[:space:]')
    if ! printf '%s' "$SLIPPAGE_VALUE" | grep -Eq '^[0-9]+$'; then
        echo "${RED}❌ Unexpected get_slippage_tolerance response from $INSPECT_CONTRACT ($INSPECT_NETWORK): '$INSPECT_RESULT'${NC}" >&2
        exit 1
    fi

    if [ "$INSPECT_JSON" = true ]; then
        printf '{"contract":"%s","network":"%s","slippage_tolerance":%s}\n' \
            "$INSPECT_CONTRACT" "$INSPECT_NETWORK" "$SLIPPAGE_VALUE"
    else
        # Basis points -> percentage (e.g. 50 bps = 0.50%).
        SLIPPAGE_PCT=$(awk -v bps="$SLIPPAGE_VALUE" 'BEGIN { printf "%.2f", bps / 100 }')
        echo "Slippage tolerance: $SLIPPAGE_VALUE (${SLIPPAGE_PCT}%)"
    fi
    exit 0
fi
    fi
    exit 0
fi

if [ -z "$CONTRACT_NAME" ]; then
    echo "${RED}❌ Usage: $0 <contract_name> [network] [--config <path>] [--wasm-dir <dir> | --wasm <path>] [--confirm-mainnet]${NC}" >&2
    echo "   Valid contract names: ${CONTRACTS[*]}" >&2
    exit 1
fi

# Prebuilt-artifact mode: when an explicit WASM path or directory is supplied,
# deploy exactly those bytes and never rebuild from source. This is what CI
# uses so the reviewed/staged workflow artifacts are the deployment input.
if [ -n "$WASM_DIR" ] && [ -n "$WASM_FILE" ]; then
    echo "${RED}❌ --wasm-dir and --wasm are mutually exclusive.${

# Reject path separators / traversal sequences outright. This runs before any
# manifest path is built so invalid input never touches the filesystem.
case "$NETWORK" in
    */*|*\\*|*..*)
        echo "${RED}❌ Invalid network name: '$NETWORK'${NC}" >&2
        echo "   Network names must not contain path separators or '..'." >&2
        echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
        exit 1
        ;;
esac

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

OUTPUT_FILE="$PROJECT_ROOT/contract-ids-$NETWORK.json"
# Shared lock guarding the manifest read-modify-write
