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

describe('delivery_created event fixture (#937)', () => {
  const fixture = loadFixture('delivery_created');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['delivery_created']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DeliveryCreatedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically, decoded as a plain object.
    const data = decodeData(fixture) as { delivery_id: bigint; sender: string };
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.sender).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('user_registered event fixture (#967)', () => {
  const fixture = loadFixture('user_registered');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['user_registered']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // UserRegisteredEvent is a named struct with a single `user` field: an
    // ScVal::Map with one Symbol key, decoded as a plain object.
    const data = decodeData(fixture) as { user: string };
    expect(typeof data.user).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('escrow_released event fixture (#942)', () => {
  const fixture = loadFixture('escrow_released');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['escrow_released']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::EscrowReleasedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically (amount, delivery_id, driver,
    // platform_fee), decoded as a plain object.
    const data = decodeData(fixture) as {
      amount: bigint;
      delivery_id: bigint;
      driver: string;
      platform_fee: bigint;
    };
    expect(typeof data.amount).toBe('bigint');
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.driver).toBe('string');
    expect(typeof data.platform_fee).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('driver_assigned event fixture (#939)', () => {
  const fixture = loadFixture('driver_assigned');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['driver_assigned']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DriverAssignedEvent is a named struct: an ScVal::Map
    // with Symbol keys already in alphabetical order (delivery_id, driver),
    // decoded as a plain object.
    const data = decodeData(fixture) as { delivery_id: bigint; driver: string };
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.driver).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('delivery_confirmed event fixture (#940)', () => {
  const fixture = loadFixture('delivery_confirmed');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['delivery_confirmed']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DeliveryConfirmedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically (delivery_id, recipient,
    // timestamp), decoded as a plain object.
    const data = decodeData(fixture) as {
      delivery_id: bigint;
      recipient: string;
      timestamp: bigint;
    };
    expect(typeof data.delivery_id).toBe('bigint');
    expect(typeof data.recipient).toBe('string');
    expect(typeof data.timestamp).toBe('bigint');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('delivery_metadata_updated event fixture (#941)', () => {
  const fixture = loadFixture('delivery_metadata_updated');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['delivery_metadata_updated']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // Data is the raw tuple (delivery_id, sender), not a named struct —
    // see the fixture's own note. DeliveryId is a Rust tuple-struct
    // wrapping one u64, which encodes as a one-element ScVal::Vec rather
    // than transparently as the bare number, so the first element decodes
    // as a one-item array, not a bare bigint.
    const data = decodeData(fixture) as [unknown[], string];
    expect(Array.isArray(data)).toBe(true);
    expect(data).toHaveLength(2);
    expect(Array.isArray(data[0])).toBe(true);
    expect(typeof data[0][0]).toBe('bigint');
    expect(typeof data[1]).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('driver_registered event fixture (#964)', () => {
  const fixture = loadFixture('driver_registered');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['driver_registered']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DriverRegisteredEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically (driver, kyc_verified, starting_score).
    const data = decodeData(fixture) as {
      driver: string;
      kyc_verified: boolean;
      starting_score: number;
    };
    expect(typeof data.driver).toBe('string');
    expect(typeof data.kyc_verified).toBe('boolean');
    expect(typeof data.starting_score).toBe('number');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('driver_suspended event fixture (#965)', () => {
  const fixture = loadFixture('driver_suspended');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['driver_suspended']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::DriverSuspendedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically (admin, driver).
    const data = decodeData(fixture) as {
      admin: string;
      driver: string;
    };
    expect(typeof data.admin).toBe('string');
    expect(typeof data.driver).toBe('string');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('reputation_decreased event fixture (#970)', () => {
  const fixture = loadFixture('reputation_decreased');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['reputation_decreased']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::ReputationDecreasedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically (applied_delta, driver, new_score,
    // points, previous_score).
    const data = decodeData(fixture) as {
      applied_delta: number;
      driver: string;
      new_score: number;
      points: number;
      previous_score: number;
    };
    expect(typeof data.applied_delta).toBe('number');
    expect(typeof data.driver).toBe('string');
    expect(typeof data.new_score).toBe('number');
    expect(typeof data.points).toBe('number');
    expect(typeof data.previous_score).toBe('number');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});

describe('reputation_awarded event fixture (#971)', () => {
  const fixture = loadFixture('reputation_awarded');

  const run = fixture.generated ? test : test.skip;
  run(`decodes topic order, value types and payload (${fixture.regenerate})`, () => {
    const topics = decodeTopics(fixture);
    expect(topics).toEqual(['reputation_awarded']);
    expect(topics).toEqual(fixture.expectedDecoded.topics);

    // shared_types::ReputationAwardedEvent is a named struct: an ScVal::Map
    // with Symbol keys sorted alphabetically (applied_delta, driver, new_score,
    // points, previous_score).
    const data = decodeData(fixture) as {
      applied_delta: number;
      driver: string;
      new_score: number;
      points: number;
      previous_score: number;
    };
    expect(typeof data.applied_delta).toBe('number');
    expect(typeof data.driver).toBe('string');
    expect(typeof data.new_score).toBe('number');
    expect(typeof data.points).toBe('number');
    expect(typeof data.previous_score).toBe('number');
    expect(data).toEqual(fixture.expectedDecoded.data);
  });
});
