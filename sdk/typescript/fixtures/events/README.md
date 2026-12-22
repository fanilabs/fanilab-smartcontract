# Event compatibility fixtures

Each `*.json` file in this directory is a reproducible wire-format example
for one on-chain event, used by
`sdk/typescript/src/__tests__/event-fixtures.test.ts` to prove the SDK
decodes a real contract-emitted event correctly.

## Status: XDR bytes not yet generated

The fixtures in this directory were added for issues #937, #938, #943, #944, #945,
#946, #967, #939, #940, #941 and #942, each of which has a matching Rust test
(see each fixture's `regenerate` field) that:

1. Exercises the real contract function with the deterministic inputs
   recorded in the fixture's `expectedDecoded` field, inside a Soroban test
   `Env`.
2. Asserts the decoded `Val` shape of the resulting event directly — these
   assertions do not depend on XDR bytes and are real, currently-correct
   regression tests on their own.
3. Prints the event's topics and data as base64-encoded Stellar XDR,
   delimited by `FIXTURE_JSON_BEGIN` / `FIXTURE_JSON_END` markers, for a
   human to copy into this fixture's `topicsXdrBase64` / `dataXdrBase64`
   fields.

The actual base64 XDR strings in these fixtures are intentionally **not**
checked in yet. Hand-deriving Soroban/Stellar XDR bytes correctly — the
exact `Address` encoding (StrKey-decoded 32-byte key plus discriminant),
`Int128Parts` hi/lo splitting, `ScMap` entries sorted by field name, and the
fact that a Rust tuple-struct wrapping a single field (like `DeliveryId`)
encodes as a *one-element* `ScVal::Vec`, not transparently as its inner
value — is easy to get subtly wrong without actually running the encoder.
A wrong-but-plausible-looking fixture would be worse than an honestly
incomplete one, so these fixtures ship with the real generator test and
real expected *decoded* values, but the real encoded bytes must be
generated once by running the Rust test.

## Regenerating a fixture's XDR bytes

For each fixture, run the `regenerate` command it lists, e.g.:

```sh
cargo test -p delivery_contract --lib fixture_delivery_cancelled_event_xdr -- --nocapture
```

Copy the base64 strings printed between `FIXTURE_JSON_BEGIN` and
`FIXTURE_JSON_END` into that fixture's `topicsXdrBase64` and
`dataXdrBase64` fields, and flip `generated` to `true`. The decode test in
`event-fixtures.test.ts` skips any fixture with `generated: false` (with a
clear skip reason) and runs the full topic/type/payload assertions once a
fixture is marked `generated: true`.

## Fixture JSON shape

```jsonc
{
  "event": "delivery_cancelled",        // topic symbol string
  "contract": "delivery_contract",      // emitting contract crate
  "producer": "cancel_delivery",        // emitting function
  "generated": false,                   // true once real XDR bytes are filled in below
  "topicsXdrBase64": null,              // string[] of base64 ScVal XDR, one per topic
  "dataXdrBase64": null,                // base64 ScVal XDR of the event data payload
  "expectedDecoded": {                  // what `scValToNative` should produce, once generated
    "topics": ["delivery_cancelled"],
    "data": { "...": "..." }
  },
  "regenerate": "cargo test -p delivery_contract --lib fixture_delivery_cancelled_event_xdr -- --nocapture"
}
```
