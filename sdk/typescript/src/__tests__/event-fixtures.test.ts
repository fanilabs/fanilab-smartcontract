import * as fs from 'fs';
import * as path from 'path';
import { scValToNative, xdr } from '@stellar/stellar-sdk';

/**
 * Issues #943-#946 — event compatibility fixtures.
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
  expectedDecoded: { topics: string[]; data: unknown; note?: string };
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

describe('delivery_created event fixture (#937)', () => {
  const fixture = loadFixture('delivery_created');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['delivery_created']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DeliveryCreatedEvent is a named #[contracttype] struct
    // with fields (delivery_id: u64, sender: Address). Both keys are already
    // alphabetical, so the ScVal::Map encodes them in that order.
    // scValToNative decodes the map as a plain JS object.
    const data = decodeData(fixture) as { delivery_id: bigint; sender: string };
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.sender).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('escrow_funded event fixture (#938)', () => {
  const fixture = loadFixture('escrow_funded');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['escrow_funded']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::EscrowFundedEvent's fields (delivery_id, sender, token,
    // amount) are reordered alphabetically (amount, delivery_id, sender,
    // token) when encoded as an ScVal::Map with Symbol keys.
    // scValToNative decodes the map as a plain JS object with those keys.
    const data = decodeData(fixture) as {
      amount: bigint;
      delivery_id: bigint;
      sender: string;
      token: string;
    };
    expect(typeof data.amount).toBe('bigint');
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.sender).toBe('string');
    expect(typeof data.token).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});
