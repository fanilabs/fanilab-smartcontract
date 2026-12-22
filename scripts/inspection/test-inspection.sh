#!/bin/bash

# Automated regression tests for the read-only inspection commands (#986, #989, #990, #991).
# Uses a stubbed `stellar` CLI in a temporary directory so no RPC calls or
# signing keys are required.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

CONTRACT_ADDR="CCJ3QHXLFNUDQ5CYSSKZFP2DWOPJXJ4V6D24SBQYUJIBSDTFTQBBKFDE"
TARGET_CONTRACT="CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM"
PROPOSER_ADDR="GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"

PASS=0
FAIL=0

STUB_CLI="$TMP_DIR/stellar"
cat >"$STUB_CLI" <<'EOF'
#!/bin/bash
if [ "${STUB_MODE:-ok}" = "rpc_fail" ]; then
    echo "error: RPC connection refused (simulated)" >&2
    exit 1
fi
if [ "${STUB_MODE:-ok}" = "bad_output" ]; then
    echo "not-a-valid-response"
    exit 0
fi

# Extract function name after `--`
fn=""
seen_dash=false
for arg in "$@"; do
    if [ "$seen_dash" = true ]; then
        fn="$arg"
        break
    fi
    if [ "$arg" = "--" ]; then
        seen_dash=true
    fi
done

case "$fn" in
    get_protocol_version)
        echo "1"
        ;;
    get_identity_contract|get_escrow_contract)
        if [ "${STUB_NONE:-false}" = "true" ]; then
            echo "null"
        else
            echo "\"${STUB_TARGET_CONTRACT}\""
        fi
        ;;
    get_pending_escrow_contract)
        if [ "${STUB_NONE:-false}" = "true" ]; then
            echo "null"
        else
            printf '{"activates_at":1700000000,"address":"%s","proposed_by":"%s"}\n' \
                "${STUB_TARGET_CONTRACT}" "${STUB_PROPOSER_ADDR}"
        fi
        ;;
    *)
        echo "error: unknown function $fn" >&2
        exit 1
        ;;
esac
EOF
chmod +x "$STUB_CLI"

export STELLAR_CLI="$STUB_CLI"
export STUB_TARGET_CONTRACT="$TARGET_CONTRACT"
export STUB_PROPOSER_ADDR="$PROPOSER_ADDR"

assert_eq() {
    local name="$1" expected="$2" actual="$3"
    if [ "$expected" = "$actual" ]; then
        PASS=$((PASS + 1))
    else
        echo "FAIL [$name]: expected '$expected', got '$actual'" >&2
        FAIL=$((FAIL + 1))
    fi
}

assert_contains() {
    local name="$1" needle="$2" haystack="$3"
    if printf '%s' "$haystack" | grep -Fq "$needle"; then
        PASS=$((PASS + 1))
    else
        echo "FAIL [$name]: expected output to contain '$needle', got '$haystack'" >&2
        FAIL=$((FAIL + 1))
    fi
}

run_capture() {
    local out_file="$TMP_DIR/out" err_file="$TMP_DIR/err"
    set +e
    "$@" >"$out_file" 2>"$err_file"
    LAST_RC=$?
    set -e
    LAST_OUT="$(cat "$out_file")"
    LAST_ERR="$(cat "$err_file")"
}

# 1. #986 escrow-get-protocol-version.sh
ESCROW_VERSION_CMD="$SCRIPT_DIR/escrow-get-protocol-version.sh"

run_capture "$ESCROW_VERSION_CMD" testnet "$CONTRACT_ADDR"
assert_eq "986 terminal rc" "0" "$LAST_RC"
assert_contains "986 terminal out" "protocol_version: 1" "$LAST_OUT"

run_capture "$ESCROW_VERSION_CMD" testnet "$CONTRACT_ADDR" --json
assert_eq "986 json rc" "0" "$LAST_RC"
assert_eq "986 json val" "1" "$(printf '%s' "$LAST_OUT" | jq -r '.protocol_version')"
assert_eq "986 json fn" "get_protocol_version" "$(printf '%s' "$LAST_OUT" | jq -r '.function')"

# 2. #989 fleet-get-identity-contract.sh
FLEET_IDENTITY_CMD="$SCRIPT_DIR/fleet-get-identity-contract.sh"

run_capture "$FLEET_IDENTITY_CMD" testnet "$CONTRACT_ADDR"
assert_eq "989 terminal rc" "0" "$LAST_RC"
assert_contains "989 terminal out" "identity_contract: $TARGET_CONTRACT" "$LAST_OUT"

run_capture "$FLEET_IDENTITY_CMD" testnet "$CONTRACT_ADDR" --json
assert_eq "989 json rc" "0" "$LAST_RC"
assert_eq "989 json val" "$TARGET_CONTRACT" "$(printf '%s' "$LAST_OUT" | jq -r '.identity_contract')"

STUB_NONE=true run_capture "$FLEET_IDENTITY_CMD" testnet "$CONTRACT_ADDR" --json
assert_eq "989 json none rc" "0" "$LAST_RC"
assert_eq "989 json none val" "null" "$(printf '%s' "$LAST_OUT" | jq -r '.identity_contract')"

# 3. #990 fleet-get-pending-escrow-contract.sh
FLEET_PENDING_CMD="$SCRIPT_DIR/fleet-get-pending-escrow-contract.sh"

run_capture "$FLEET_PENDING_CMD" testnet "$CONTRACT_ADDR"
assert_eq "990 terminal rc" "0" "$LAST_RC"
assert_contains "990 terminal addr" "address:      $TARGET_CONTRACT" "$LAST_OUT"
assert_contains "990 terminal proposer" "proposed_by:  $PROPOSER_ADDR" "$LAST_OUT"
assert_contains "990 terminal activates_at" "activates_at: 1700000000" "$LAST_OUT"

run_capture "$FLEET_PENDING_CMD" testnet "$CONTRACT_ADDR" --json
assert_eq "990 json rc" "0" "$LAST_RC"
assert_eq "990 json addr" "$TARGET_CONTRACT" "$(printf '%s' "$LAST_OUT" | jq -r '.pending_escrow_contract.address')"
assert_eq "990 json activates_at" "1700000000" "$(printf '%s' "$LAST_OUT" | jq -r '.pending_escrow_contract.activates_at')"

STUB_NONE=true run_capture "$FLEET_PENDING_CMD" testnet "$CONTRACT_ADDR" --json
assert_eq "990 json none rc" "0" "$LAST_RC"
assert_eq "990 json none val" "null" "$(printf '%s' "$LAST_OUT" | jq -r '.pending_escrow_contract')"

# 4. #991 fleet-get-escrow-contract.sh
FLEET_ESCROW_CMD="$SCRIPT_DIR/fleet-get-escrow-contract.sh"

run_capture "$FLEET_ESCROW_CMD" testnet "$CONTRACT_ADDR"
assert_eq "991 terminal rc" "0" "$LAST_RC"
assert_contains "991 terminal out" "escrow_contract: $TARGET_CONTRACT" "$LAST_OUT"

run_capture "$FLEET_ESCROW_CMD" testnet "$CONTRACT_ADDR" --json
assert_eq "991 json rc" "0" "$LAST_RC"
assert_eq "991 json val" "$TARGET_CONTRACT" "$(printf '%s' "$LAST_OUT" | jq -r '.escrow_contract')"

STUB_NONE=true run_capture "$FLEET_ESCROW_CMD" testnet "$CONTRACT_ADDR"
assert_eq "991 none terminal rc" "0" "$LAST_RC"
assert_contains "991 none terminal out" "escrow_contract: none" "$LAST_OUT"

# 5. Argument validation & RPC failure tests across all 4 scripts
for cmd in "$ESCROW_VERSION_CMD" "$FLEET_IDENTITY_CMD" "$FLEET_PENDING_CMD" "$FLEET_ESCROW_CMD"; do
    name="$(basename "$cmd")"

    run_capture "$cmd"
    assert_eq "$name missing args rc" "1" "$LAST_RC"
    assert_contains "$name missing args err" "Usage:" "$LAST_ERR"

    run_capture "$cmd" invalidnet "$CONTRACT_ADDR"
    assert_eq "$name bad net rc" "1" "$LAST_RC"
    assert_contains "$name bad net err" "Unsupported network" "$LAST_ERR"

    run_capture "$cmd" "../testnet" "$CONTRACT_ADDR"
    assert_eq "$name traversal net rc" "1" "$LAST_RC"
    assert_contains "$name traversal net err" "Invalid network name" "$LAST_ERR"

    STUB_MODE=rpc_fail run_capture "$cmd" testnet "$CONTRACT_ADDR"
    assert_eq "$name rpc fail rc" "1" "$LAST_RC"
    assert_eq "$name rpc fail empty stdout" "" "$LAST_OUT"
    assert_contains "$name rpc fail err" "RPC connection refused (simulated)" "$LAST_ERR"

    STUB_MODE=bad_output run_capture "$cmd" testnet "$CONTRACT_ADDR"
    assert_eq "$name bad output rc" "1" "$LAST_RC"
    assert_contains "$name bad output err" "Unexpected" "$LAST_ERR"
done

echo "Inspection tests: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
