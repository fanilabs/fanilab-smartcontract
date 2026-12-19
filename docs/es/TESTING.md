# Testing

This document explains how to run the test suites for this project, including the SDK encoder parity tests.

## Running tests

The project uses a single test runner for all packages. From the repository root, run:

```bash
npm test
```

To run tests for a single package, use the workspace filter:

```bash
npm test --workspace=packages/core
```

To run a single test file:

```bash
npm test -- path/to/file.test.ts
```

To run tests in watch mode:

```bash
npm test -- --watch
```

## SDK encoder parity tests

The SDK encoder parity tests verify that every SDK encoder produces output identical to the reference encoder. These tests live in `packages/encoders/__tests__/parity.test.ts`.

Each encoder must implement the shared encoder interface and pass the parity suite. To run only the parity tests:

```bash
npm test -- packages/encoders/__tests__/parity.test.ts
```

When you add a new encoder, add a corresponding entry to the parity test matrix so it is covered automatically.

### Updating fixtures

Parity fixtures are stored in `packages/encoders/__tests__/fixtures/`. If the reference encoder output changes intentionally, regenerate the fixtures with:

```bash
npm run fixtures:update
```

Review the diff carefully before committing regenerated fixtures.

## Continuous integration

CI runs the full test suite on every pull request. See [CONTRIBUTING.md](../../CONTRIBUTING.md) for details on the review process, and [TRANSLATIONS.md](../TRANSLATIONS.md) for information about translated documentation.