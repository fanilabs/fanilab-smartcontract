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
# Read-only escrow inspection:
#   ./deploy-contract.sh --inspect-escrow <network> <contract_address> [--json]
#
#   Calls the read-only contract function `get_admin(env: Env) -> Address`
#   and prints the escrow admin address for terminal use. Pass --json to emit
#   machine-readable JSON for automation. No transaction is signed or submitted.
#
#   Example:
#     $ ./deploy-contract.sh --inspect-escrow testnet CABC...XYZ
#     Escrow admin: GADMIN...ABC
#     $ ./deploy-contract.sh --inspect-escrow testnet CABC...XYZ --json
#     {"network":"testnet","contract":"CABC...XYZ","function":"get_admin","admin":"GADMIN...ABC"}

set -e

CONFIG_FILE=""
CONFIRM_MAINNET=false
WASM_DIR=""
WASM_FILE=""
INSPECT_ESCROW=false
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
        --inspect-escrow)
            INSPECT_ESCROW=true
            shift
            ;;
        --json)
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

# Read-only escrow inspection mode. Calls `get_admin(env: Env) -> Address`
# on the given escrow contract and prints the result. Never signs or submits a
# transaction. Requires a supported network and a contract address.
if [ "$INSPECT_ESCROW" = true ]; then
    INSPECT_NETWORK=${ARGS[0]:-}
    INSPECT_CONTRACT=${ARGS[1]:-}

    if [ -z "$INSPECT_NETWORK" ] || [ -z "$INSPECT_CONTRACT" ]; then
        echo "${RED}❌ Usage: $0 --inspect-escrow <network> <contract_address> [--json]${NC}" >&2
        echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
        exit 1
    fi

    case "$INSPECT_NETWORK" in
        */*|*\\*|*..*)
            echo "${RED}❌ Invalid network name: '$INSPECT_NETWORK'${NC}" >&2
            echo "   Supported networks: ${SUPPORTED_NETWORKS[*]}" >&2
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

    if ! command -v jq &> /dev/null; then
        echo "${RED}❌ jq not found. It is required to parse contract output.${NC}" >&2
        echo "   Install it from https://jqlang.github.io/jq/" >&2
        exit 1
    fi

    # Read-only invocation of get_admin(env: Env) -> Address.
    if ! INSPECT_RAW=$(stellar contract invoke \
        --id "$INSPECT_CONTRACT" \
        --network "$INSPECT_NETWORK" \
        -- get_admin 2>&1); then
        echo "${RED}❌ Failed to call get_admin on $INSPECT_CONTRACT ($INSPECT_NETWORK)${NC}" >&2
        echo "$INSPECT_RAW" >&2
        exit 1
    fi

    # The CLI prints the Address return value as a quoted Stellar address.
    ESCROW_ADMIN=$(printf '%s' "$INSPECT_RAW" | tr -d '"' | tr -d '[:space:]')
    if ! printf '%s' "$ESCROW_ADMIN" | grep -Eq '^[GC][A-Z2-7]{55}$'; then
        echo "${RED}❌ Unexpected get_admin output: '$INSPECT_RAW'${NC}" >&2
        exit 1
    fi

    if [ "$JSON_OUTPUT" = true ]; then
        jq -n \
            --arg network "$INSPECT_NETWORK" \
            --arg contract "$INSPECT_CONTRACT" \
            --arg admin "$ESCROW_ADMIN" \
            '{network: $network, contract: $contract, function: "get_admin", admin: $admin}'
    else
        echo "Escrow admin: $ESCROW_ADMIN"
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

/* … truncated 4309 chars — edit only what you need near the top … */
