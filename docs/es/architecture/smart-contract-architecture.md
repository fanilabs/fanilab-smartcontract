# FaniLab Smart Contract Architecture

This document describes the architecture of the FaniLab smart contracts, including the `shared_types` library and the `delivery_contract` contract.

## Overview

FaniLab's smart contracts are built on the Soroban smart contract platform for the Stellar network. The architecture consists of:

1. **`shared_types`** — a shared library containing common types, enums, and error definitions used across contracts.
2. **`delivery_contract`** — the core contract that manages the delivery lifecycle, including creation, assignment, tracking, and completion of deliveries.

## `shared_types` (Library)

The `shared_types` library provides reusable data structures and definitions shared between contracts. It is not deployed on-chain; instead, it is compiled into each contract that depends on it.

### Key Types

- **`DeliveryStatus`** — an enum representing the current state of a delivery:
  - `Created` — the delivery has been created but not yet assigned.
  - `Assigned` — the delivery has been assigned to a courier.
  - `InTransit` — the delivery is currently in transit.
  - `Delivered` — the delivery has been successfully delivered.
  - `Cancelled` — the delivery has been cancelled.
  - `Disputed` — the delivery is under dispute.

- **`Delivery`** — a struct containing the core delivery data:
  - `id` — unique identifier for the delivery.
  - `sender` — address of the sender.
  - `recipient` — address of the recipient.
  - `courier` — address of the assigned courier (optional).
  - `status` — current `DeliveryStatus`.
  - `created_at` — timestamp of creation.
  - `updated_at` — timestamp of the last update.

- **`Error`** — an enum of contract error codes, including:
  - `Unauthorized` — caller is not authorized to perform the action.
  - `NotFound` — the requested resource was not found.
  - `InvalidStatus` — the operation is not valid for the current status.
  - `AlreadyAssigned` — the delivery is already assigned to a courier.

### Usage

Contracts import `shared_types` to ensure consistent data representation and error handling:

```rust
use shared_types::{Delivery, DeliveryStatus, Error};
```

## `delivery_contract`

The `delivery_contract` is the primary contract responsible for managing deliveries on-chain.

### Functions

- **`create_delivery`** — creates a new delivery with the given sender, recipient, and metadata. Returns the new delivery ID.
- **`assign_courier`** — assigns a courier to an existing delivery. Only the sender can assign a courier.
- **`update_status`** — updates the status of a delivery. Only the assigned courier or sender can update the status, depending on the transition.
- **`complete_delivery`** — marks a delivery as `Delivered`. Only the assigned courier can complete a delivery.
- **`cancel_delivery`** — cancels a delivery. Only the sender can cancel a delivery that has not yet been delivered.
- **`get_delivery`** — retrieves the details of a delivery by ID.
- **`list_deliveries`** — lists deliveries, optionally filtered by status or participant.

### Storage

The contract stores delivery data in persistent storage keyed by delivery ID. Indexes are maintained for efficient querying by sender, recipient, and courier.

### Events

The contract emits events for key state changes:

- `delivery_created` — emitted when a new delivery is created.
- `courier_assigned` — emitted when a courier is assigned.
- `status_updated` — emitted when a delivery status changes.
- `delivery_completed` — emitted when a delivery is completed.
- `delivery_cancelled` — emitted when a delivery is cancelled.

## Delivery Lifecycle

The following diagram illustrates the delivery lifecycle:

```mermaid
stateDiagram-v2
    [*] --> Created
    Created --> Assigned: assign_courier
    Assigned --> InTransit: update_status
    InTransit --> Delivered: complete_delivery
    InTransit --> Disputed: update_status
    Created --> Cancelled: cancel_delivery
    Assigned --> Cancelled: cancel_delivery
    Disputed --> Delivered: complete_delivery
    Disputed --> Cancelled: cancel_delivery
    Delivered --> [*]
    Cancelled --> [*]
```

## Security Considerations

- **Authorization** — all state-changing functions verify that the caller is authorized to perform the action.
- **Status transitions** — the contract enforces valid status transitions and rejects invalid ones with `InvalidStatus`.
- **Reentrancy** — the contract follows the checks-effects-interactions pattern to prevent reentrancy issues.
- **Input validation** — all inputs are validated before processing.

## Related Documentation

- [Translation Guide](../../TRANSLATIONS.md)
- [Smart Contract Architecture (English)](../../architecture/smart-contract-architecture.md)