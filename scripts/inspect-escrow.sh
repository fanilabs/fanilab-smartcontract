#!/usr/bin/env bash
# Read-only escrow inspection helper.
#
# Calls the escrow contract's `get_token(env: Env) -> Address` entrypoint and
# prints the token address for terminal use. Supports machine-readable JSON
# output for automation.
#
# Usage:
#   scripts/inspect-escrow.sh --network <testnet|mainnet|futurenet> \
#       --contract <CONTRACT_ID> [--json]
#
# Example:
#   $ scripts/inspect-escrow.sh --network testnet \
#       --contract CABC...XYZ
#   network:  testnet
#   contract: CABC...XYZ
#   token:    GTOKEN...ADDR
#
#   $ scripts/inspect-escrow.sh --network testnet \
#       --contract CABC...XYZ --json
#   {"network":"testnet","contract":"CABC...XYZ","token":"GTOKEN...ADDR"}
#
# Environment:
#   SOROBAN_CLI  Override the soroban/stellar CLI binary (default: soroban).
#                Useful for stubbing the CLI in tests.

set -euo pipefail

NETWORK=""
CONTRACT=""
JSON_OUTPUT="false"

usage() {
  cat >&2 <<'EOF'
Usage: inspect-escrow.sh --network <network> --contract <contract_id> [--json]

Read-only inspection of an escrow contract's token address via get_token.

Options:
  --network <name>     Target network (e.g. testnet, mainnet, futurenet). Required.
  --contract <id>      Escrow contract address. Required.
  --json               Emit machine-readable JSON output.
  -h, --help           Show this help message.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --network)
      [[ $# -ge 2 ]] || { echo "error: --network requires a value" >&2; usage; exit 2; }
      NETWORK="$2"; shift 2 ;;
    --contract)
      [[ $# -ge 2 ]] || { echo "error: --contract requires a value" >&2; usage; exit 2; }
      CONTRACT="$2"; shift 2 ;;
    --json)
      JSON_OUTPUT="true"; shift ;;
    -h|--help)
      usage; exit 0 ;;
    *)
      echo "error: unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done

if [[ -z "$NETWORK" ]]; then
  echo "error: --network is required" >&2
  usage
  exit 2
fi

if [[ -z "$CONTRACT" ]]; then
  echo "error: --contract is required" >&2
  usage
  exit 2
fi

CLI="${SOROBAN_CLI:-soroban}"

if ! command -v "$CLI" >/dev/null 2>&1; then
  echo "error: CLI '$CLI' not found in PATH" >&2
  exit 127
fi

# Invoke the read-only get_token(env: Env) -> Address entrypoint.
if ! TOKEN="$("$CLI" contract invoke \
    --network "$NETWORK" \
    --id "$CONTRACT" \
    -- get_token 2>/tmp/inspect-escrow.err)"; then
  echo "error: failed to invoke get_token on $CONTRACT ($NETWORK)" >&2
  cat /tmp/inspect-escrow.err >&2 || true
  exit 1
fi

TOKEN="$(printf '%s' "$TOKEN" | tr -d '[:space:]')"

if [[ -z "$TOKEN" ]]; then
  echo "error: get_token returned an empty address" >&2
  exit 1
fi

if [[ "$JSON_OUTPUT" == "true" ]]; then
  printf '{"network":"%s","contract":"%s","token":"%s"}\n' \
    "$NETWORK" "$CONTRACT" "$TOKEN"
else
  printf 'network:  %s\n' "$NETWORK"
  printf 'contract: %s\n' "$CONTRACT"
  printf 'token:    %s\n' "$TOKEN"
fi
