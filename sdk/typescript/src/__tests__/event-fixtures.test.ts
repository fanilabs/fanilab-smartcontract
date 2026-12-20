import * as fs from 'fs';
import * as path from 'path';
import { scValToNative, xdr } from '@stellar/stellar-sdk';

/**
 * Issues #943-#946, #956, #957, #959, #963 — event compatibility fixtures.
 *
 * Each fixture in `sdk/typescript/fixtures/events/*.json` is a reproducible
 * wire-format example for one on-chain event, produced by a matching Rust
 * test (see each fixture's `regenerate` field, or
 * `sdk/typescript/fixtures/events/README.md`) that exercises the real
 * contract emission path with deterministic inputs.
 *
 * As of this change, the fixtures' `topicsXdrBase64`/`dataXdrBase64` fields
 * are still `null` — the real base64 XDR bytes must be generated once by
 * running the Rust test named in `regenerate` and copying its printed
 * output in, per the README. Hand-deriving those bytes without running the
 * encoder risks checking in a fixture that looks plausible but decodes
 * incorrectly, which is worse than no fixture at all. Until a fixture is
 * marked `generated: true`, its test below is skipped with a clear reason
 * rather than silently passing or failing.
 *
 * This suite relies on the real `@stellar/stellar-sdk` XDR codec (as
 * `settlement.client.test.ts` already does), so it must run the same way
 * that suite does: via `npm test`, which passes
 * `--experimental-vm-modules` for the SDK's ESM-only dependency.
 */

interface EventFixture {
  event: string;
  contract: string;
  producer: string;
  generated: boolean;
  topicsXdrBase64: string[] | null;
  dataXdrBase64: string | null;
  expectedDecoded: { topics: unknown[]; data: unknown; note?: string };
  regenerate: string;
}

function loadFixture(name: string): EventFixture {
  const file = path.join(__dirname, '..', '..', 'fixtures', 'events', `${name}.json`);
  return JSON.parse(fs.readFileSync(file, 'utf8')) as EventFixture;
}

function decodeTopics(fixture: EventFixture): unknown[] {
  return (fixture.topicsXdrBase64 as string[]).map((b64) =>
    scValToNative(xdr.ScVal.fromXDR(b64, 'base64')),
  );
}

function decodeData(fixture: EventFixture): unknown {
  return scValToNative(xdr.ScVal.fromXDR(fixture.dataXdrBase64 as string, 'base64'));
}

describe('delivery_cancelled event fixture (#946)', () => {
  const fixture = loadFixture('delivery_cancelled');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['delivery_cancelled']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // Data is the tuple (delivery_id, sender, refund_amount). DeliveryId is
    // a Rust tuple-struct wrapping one u64, which encodes as a one-element
    // ScVal::Vec rather than transparently as the bare number, so the first
    // element decodes as a one-item array, not a bare bigint.
    const data = decodeData(fixture) as [unknown[], string, bigint];
    expect(Array.isArray(data)).toBe(true);
    expect(data).toHaveLength(3);
    expect(Array.isArray(data[0])).toBe(true);
    expect(typeof data[0][0]).toBe('bigint');
    expect(typeof data[1]).toBe('string');
    expect(typeof data[2]).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('delivery_disputed event fixture (#944)', () => {
  const fixture = loadFixture('delivery_disputed');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['delivery_disputed']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // DeliveryDisputedEvent is a named struct: an ScVal::Map with Symbol
    // keys sorted alphabetically, decoded as a plain object.
    const data = decodeData(fixture) as {
      delivery_id: bigint;
      reporter: string;
      timestamp: bigint;
    };
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.reporter).toBe('string');
    expect(typeof data.timestamp).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('dispute_resolved event fixture (#945)', () => {
  const fixture = loadFixture('dispute_resolved');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['dispute_resolved']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DisputeResolvedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically, decoded as a plain object.
    // escrow_contract emits this same topic/struct for its own admin
    // resolution path; this fixture covers delivery_contract's
    // resolve_dispute emitter.
    const data = decodeData(fixture) as { delivery_id: bigint; resolver: string };
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.resolver).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('escrow_refunded event fixture (#943)', () => {
  const fixture = loadFixture('escrow_refunded');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['escrow_refunded']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::EscrowRefundedEvent's fields (delivery_id, sender,
    // amount) are reordered alphabetically (amount, delivery_id, sender)
    // when encoded as an ScVal::Map, decoded here as a plain object.
    const data = decodeData(fixture) as { amount: bigint; delivery_id: bigint; sender: string };
    expect(typeof data.amount).toBe('bigint');
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.sender).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('fleet_reactivated event fixture (#956)', () => {
  const fixture = loadFixture('fleet_reactivated');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['fleet_reactivated']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::FleetReactivatedEvent's fields (fleet_id, caller) are
    // reordered alphabetically (caller, fleet_id) in ScVal::Map.
    const data = decodeData(fixture) as { caller: string; fleet_id: bigint };
    expect(typeof data.caller).toBe('string');
    expect(typeof data.fleet_id).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('fleet_owner_reassigned event fixture (#957)', () => {
  const fixture = loadFixture('fleet_owner_reassigned');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['fleet_owner_reassigned']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::FleetOwnerReassignedEvent's fields (fleet_id, admin,
    // old_owner, new_owner) are reordered alphabetically (admin, fleet_id,
    // new_owner, old_owner) in ScVal::Map.
    const data = decodeData(fixture) as {
      admin: string;
      fleet_id: bigint;
      new_owner: string;
      old_owner: string;
    };
    expect(typeof data.admin).toBe('string');
    expect(typeof data.fleet_id).toBe('bigint');
    expect(typeof data.new_owner).toBe('string');
    expect(typeof data.old_owner).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('dispute_raised event fixture (#959)', () => {
  const fixture = loadFixture('dispute_raised');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toHaveLength(2);
    expect(topics[0]).toBe('dispute_raised');
    expect(Array.isArray(topics[1])).toBe(true);
    expect(typeof (topics[1] as unknown[])[0]).toBe('bigint');
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DisputeRaisedEvent's fields (delivery_id, caller) are
    // reordered alphabetically (caller, delivery_id) in ScVal::Map.
    const data = decodeData(fixture) as { caller: string; delivery_id: bigint };
    expect(typeof data.caller).toBe('string');
    expect(typeof data.delivery_id).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('dispute_resolved_payout event fixture (#963)', () => {
  const fixture = loadFixture('dispute_resolved_payout');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toHaveLength(2);
    expect(topics[0]).toBe('dispute_resolved_payout');
    expect(Array.isArray(topics[1])).toBe(true);
    expect(typeof (topics[1] as unknown[])[0]).toBe('bigint');
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DisputeResolvedPayoutEvent's fields (delivery_id,
    // caller) are reordered alphabetically (caller, delivery_id) in ScVal::Map.
    const data = decodeData(fixture) as { caller: string; delivery_id: bigint };
    expect(typeof data.caller).toBe('string');
    expect(typeof data.delivery_id).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});
