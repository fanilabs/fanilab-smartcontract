# FaniLab Centralized Event System

## Overview

FaniLab uses a centralized event system to decouple components that produce events from those that consume them. Instead of direct function calls between modules, events are published to a central bus and delivered to registered subscribers. This design keeps modules independent, makes it easy to add new listeners without modifying publishers, and provides a single place to observe and debug event flow.

The event system is built on top of the `tokio` runtime and uses `tokio::sync::broadcast` channels for asynchronous, multi-consumer delivery. Each event type is identified by a string topic, and payloads are strongly typed Rust structs serialized as JSON when they cross process or network boundaries.

Key characteristics:

- **Topic-based routing** — events are addressed by string topics such as `"system.ready"` or `"module.started"`.
- **Typed payloads** — each topic maps to a dedicated payload struct.
- **Asynchronous delivery** — subscribers receive events through broadcast channels without blocking publishers.
- **Decoupled modules** — publishers do not know which subscribers exist.

## Module Layout

The event system lives in the `src/events` directory and is organized as follows:

```
src/events/
├── mod.rs          # Public exports and event bus initialization
├── bus.rs          # Core EventBus implementation
├── topics.rs       # Topic name constants and helpers
├── payloads.rs     # Payload struct definitions
└── subscribers.rs  # Subscriber registration and dispatch helpers
```

### `mod.rs`

Re-exports the public API of the event system and provides the `init_event_bus` function used during application startup. This is the only module that external code should import from directly.

### `bus.rs`

Contains the `EventBus` struct, which owns the broadcast channels and manages subscriptions. The bus is typically wrapped in an `Arc` so it can be shared across tasks.

### `topics.rs`

Defines all topic name constants and helper functions for constructing dynamic topic names. Centralizing topic strings here prevents typos and makes it easy to discover all available events.

### `payloads.rs`

Defines the payload structs for every event type. Each struct derives `Serialize` and `Deserialize` so it can be transmitted over the wire.

### `subscribers.rs`

Provides helpers for registering subscribers and dispatching incoming events to the correct handler based on topic.

## Topic Helpers

Topic names are defined as constants in `topics.rs`. Dynamic topics (for example, per-module topics) are constructed with helper functions.

```rust
pub const SYSTEM_READY: &str = "system.ready";
pub const SYSTEM_SHUTDOWN: &str = "system.shutdown";
pub const MODULE_STARTED: &str = "module.started";
pub const MODULE_STOPPED: &str = "module.stopped";
pub const MODULE_ERROR: &str = "module.error";

/// Returns the topic used when a specific module starts.
pub fn module_started(module_id: &str) -> String {
    format!("module.{}.started", module_id)
}

/// Returns the topic used when a specific module reports an error.
pub fn module_error(module_id: &str) -> String {
    format!("module.{}.error", module_id)
}
```

Always use these helpers instead of hardcoding topic strings. This ensures that publishers and subscribers agree on the exact topic format.

## Payload Structs

Every event carries a typed payload. The base payloads are defined in `payloads.rs`:

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemReadyPayload {
    pub version: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleStartedPayload {
    pub module_id: String,
    pub module_name: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleErrorPayload {
    pub module_id: String,
    pub message: String,
    pub timestamp: u64,
}
```

Payload structs should remain small and focused. If an event needs to carry large data, publish a reference or identifier instead of embedding the data directly.

## Usage Pattern

### Publishing an event

Publishers obtain a reference to the `EventBus` and call `publish` with a topic and payload:

```rust
use crate::events::{EventBus, topics, payloads::ModuleStartedPayload};

pub async fn notify_module_started(bus: &EventBus, module_id: &str, module_name: &str) {
    let topic = topics::module_started(module_id);
    let payload = ModuleStartedPayload {
        module_id: module_id.to_string(),
        module_name: module_name.to_string(),
        timestamp: current_timestamp(),
    };
    bus.publish(&topic, payload).await;
}
```

### Subscribing to an event

Subscribers register a handler for a topic and receive payloads asynchronously:

```rust
use crate::events::{EventBus, topics, payloads::ModuleStartedPayload};

pub async fn register_logger(bus: &EventBus) {
    let mut rx = bus.subscribe(topics::MODULE_STARTED).await;
    tokio::spawn(async move {
        while let Ok(event) = rx.recv().await {
            let payload: ModuleStartedPayload = event.payload();
            println!("Module started: {} ({})", payload.module_name, payload.module_id);
        }
    });
}
```

### Lifecycle

1. During startup, call `init_event_bus` to create the shared bus.
2. Register all subscribers before publishing any events.
3. Publish events from modules as they run.
4. On shutdown, publish `SYSTEM_SHUTDOWN` so subscribers can clean up.

## Best Practices

- **Never hardcode topic strings** — always use the constants and helpers in `topics.rs`.
- **Keep payloads serializable** — all payload structs must derive `Serialize` and `Deserialize`.
- **Avoid blocking in handlers** — subscriber handlers run on the async runtime and should not block.
- **Handle errors gracefully** — a failing subscriber should not prevent other subscribers from receiving events.
- **Document new events** — when adding a new topic, add its constant, payload struct, and a short description to this document.

## Related Documentation

- [Architecture overview](../../architecture/README.md)
- [Module system](../../architecture/modules.md)
- [Translations guide](../../TRANSLATIONS.md)