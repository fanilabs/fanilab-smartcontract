# Protocolo de Entrega

## Resumen

El `delivery_contract` gestiona el ciclo de vida de un paquete logístico en la plataforma FaniLab. Registra el estado de la entrega, las asignaciones de conductores y los metadatos a lo largo de todo el proceso de entrega — desde la creación hasta la prueba de entrega.

El protocolo de entrega está estrechamente acoplado con el **contrato de depósito en garantía (escrow)** para la liquidación financiera y con el **contrato de identidad y reputación** para la verificación de conductores.

**Estado**: Implementado (Fase 1)

---

## Máquina de Estados de la Entrega

Cada entrega sigue una máquina de estados estricta impuesta por `validate_transition()`. La implementación permite `Delivered → Disputed` durante la ventana de disputa posterior a la confirmación, y esta ventana está acotada por `dispute_time_limit` en `dispute_resolution_contract`. `Cancelled` y `Resolved` son estados terminales. `Resolved` registra que se ha aplicado un resultado de disputa al depósito en garantía; es distinto de `Delivered` y de `Cancelled`.

```
```mermaid
flowchart LR
    Pending --> Active --> InTransit --> Delivered
    Active --> Disputed
    InTransit --> Disputed
    Delivered --> Disputed
    Disputed --> Delivered
    Disputed --> Resolved
    Pending --> Cancelled
    Active --> Cancelled
    InTransit --> Cancelled
```

### Transiciones Permitidas

| Desde        | Hasta       | Disparador                                                       |
|--------------|-------------|-------------------------------------------------------------------|
| `Pending`    | `Active`    | El remitente financia el depósito en garantía → la entrega pasa a activa |
| `Pending`    | `Cancelled` | El remitente cancela antes de financiar                           |
| `Active`     | `InTransit` | El conductor recoge el paquete y lo confirma                      |
| `Active`     | `Disputed`  | El remitente, el destinatario o el conductor presenta una disputa |
| `Active`     | `Cancelled` | El remitente cancela la entrega                                   |
| `InTransit`  | `Delivered` | El destinatario confirma la entrega (prueba de entrega)           |
| `InTransit`  | `Disputed`  | El remitente, el destinatario o el conductor presenta una disputa |
| `InTransit`  | `Cancelled` | El remitente cancela, o se reclama un depósito en garantía expirado |
| `Delivered`  | `Disputed`  | El remitente, el destinatario o el conductor presenta una disputa dentro de la ventana configurada |
| `Disputed`   | `Delivered` | Permitido por `validate_transition()`; los puntos de entrada actuales de resolución de disputas finalizan los resultados como `Resolved` |
| `Disputed`   | `Resolved`  | El contrato de resolución de disputas aplica un reembolso, pago o división al depósito en garantía |

`Cancelled` y `Resolved` son terminales. `Delivered` sigue siendo un estado válido previo a la disputa, y la transición `Delivered → Disputed` está limitada por la ventana de disputa en lugar de ser una salida incondicional de estado terminal. Una entrega resuelta se sincroniza con un depósito en garantía `Refunded`, `Released` o `Split`; una entrega resuelta a favor del conductor se representa mediante `Resolved` con un depósito en garantía `Released`, no mediante `Delivered`.

### Registro de Entrega

```rust
pub struct DeliveryRecord {
    pub id: DeliveryId,          // u64 identifier
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>, // Assigned after Active state
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub updated_at: u64,
}
```

---

## Funciones Clave

### `init(env, admin, escrow_contract, identity_reputation_contract)`
Inicializa el contrato de entrega con:
- La dirección del administrador
- La dirección del contrato de depósito en garantía (para la coordinación de financiación/liberación)
- La dirección del contrato de identidad y reputación (para la verificación del nivel del conductor)

Revierte con `AlreadyInitialized` si se llama más de una vez.

### `create_delivery(env, sender, recipient, metadata)`
Crea una nueva entrega en estado `Pending`. El remitente:
1. Especifica la dirección del destinatario
2. Proporciona los metadatos de la entrega (origen, destino, descripción de la carga, tiempo estimado de entrega)
3. Recibe un `DeliveryId` único (contador autoincremental)

Emite un evento `delivery_created` con el ID de entrega, el remitente y los metadatos.

### `assign_driver(env, caller, delivery_id, driver)`
Asigna un conductor a una entrega. Reglas de validación:
- Solo el **remitente** o un **administrador** pueden asignar un conductor
- La entrega debe estar en estado `Active`
- El perfil del conductor debe existir en el contrato de identidad y reputación (mediante `get_driver_profile`)

Transiciona el estado a `Active` (si estaba en `Pending`) y almacena la dirección del conductor.
Emite un evento `driver_assigned`.

### `confirm_in_transit(env, driver, delivery_id)`
El conductor asignado confirma que ha recogido el paquete. Validaciones:
- Solo el conductor asignado puede llamar a esta función
- La entrega debe estar en estado `Active`

Transiciona el estado a `InTransit`.
Emite un evento `delivery_in_transit`.

### `confirm_delivery(env, recipient, delivery_id)`
El destinatario confirma la finalización de la entrega (prueba de entrega). Validaciones:
- Solo el destinatario de la entrega puede llamar a esta función
- La entrega debe estar en estado `InTransit`

Esta llamada no paga al conductor de inmediato. Transiciona la entrega a `Delivered` e invoca la función `mark_holdback_escrow` del contrato de depósito en garantía, que mueve el depósito correspondiente al estado `Holdback`. Al conductor solo se le paga después de una llamada separada a `release_holdback_escrow` por parte del destinatario o de un administrador.

`Holdback` es el estado intermedio del depósito en garantía entre la confirmación y la liquidación final: los fondos quedan reservados para el conductor, pero aún requieren el paso posterior de liberación antes de que el pago se complete.
Emite un evento `delivery_confirmed`.

### `cancel_delivery(env, caller, delivery_id)`
Cancela una entrega. El remitente está autorizado cuando el estado actual permite la transición.

Transiciones válidas: `Pending` → `Cancelled`, `Active` → `Cancelled` e `InTransit` → `Cancelled`. Las entregas en disputa se finalizan mediante la resolución de disputas y transicionan a `Resolved`, no a `Cancelled`.
Llama a la función `refund_escrow` del contrato de depósito en garantía para devolver los fondos al remitente.
Emite un evento `delivery_cancelled`.

### `dispute_delivery(env, reporter, delivery_id)`
Plantea una disputa sobre una entrega. Transiciones válidas:
- `Active` → `Disputed` (puede presentarla el remitente, el destinatario o el conductor)
- `InTransit` → `Disputed` (puede presentarla el remitente, el destinatario o el conductor)

El contrato de entrega autoriza a las mismas tres partes que los contratos de depósito en garantía y de resolución de disputas en la actualidad: remitente, destinatario y conductor. Este documento refleja la implementación en lugar de una suposición de diseño anterior; si un futuro contrato amplía o reduce ese conjunto, esta sección debe actualizarse para coincidir con la rama de autorización vigente.

Llama a la función `freeze_funds` del contrato de depósito en garantía para pausar el depósito.
Emite un evento `delivery_disputed`.

---

## Sincronización de Estados Combinados (ADR-010)

El contrato de entrega proporciona una vista `get_combined_state(delivery_id)` que obtiene tanto el registro de entrega como el registro de depósito en garantía correspondiente, y luego los valida contra los siguientes invariantes:

| Estado de la Entrega | Estado Esperado del Depósito en Garantía |
|-----------------------|--------------------------------------------|
| `Pending`              | `Locked`                                    |
| `Active`               | `Locked`                                    |
| `InTransit`            | `Locked`                                    |
| `Delivered`            | `Holdback` o `Released`                     |
| `Disputed`             | `Paused`                                    |
| `Resolved`             | `Refunded`, `Released` o `Split`            |
| `Cancelled`            | `Refunded`                                  |

Devuelve `(DeliveryRecord, EscrowRecord, is_synchronized)`. El booleano `is_synchronized` es `false` si se detecta alguna discrepancia, lo que permite a los indexadores y auditores externos a la cadena detectar una desincronización.

---

## Interacciones Entre Contratos

```
┌───────────────────┐     ┌─────────────────────┐
│  DeliveryContract  │────►│   EscrowContract    │
│                   │     │  fund_escrow         │
│  create_delivery  │     │  mark_holdback_escrow│
│  confirm_delivery │     │  release_holdback_escrow |
│  cancel_delivery  │     │  refund_escrow       │
│  dispute_delivery │     │  freeze_funds        │
│                   │     └─────────────────────┘
│  assign_driver    │────►│ IdentityReputation   │
│                   │     │  get_driver_profile  │
└───────────────────┘     └─────────────────────┘
```

---

## Eventos

| Tema                   | Emitido Por             | Carga Útil                                           |
|-------------------------|--------------------------|--------------------------------------------------------|
| `delivery_created`      | `create_delivery`        | `(delivery_id, sender, metadata)`                       |
| `driver_assigned`       | `assign_driver`          | `(delivery_id, driver)`                                 |
| `delivery_in_transit`   | `confirm_in_transit`     | `(delivery_id, driver, timestamp)`                      |
| `delivery_confirmed`    | `confirm_delivery`       | `(delivery_id, driver, timestamp)`                      |
| `delivery_cancelled`    | `cancel_delivery`        | `(delivery_id, caller)`                                 |
| `delivery_disputed`     | `dispute_delivery`       | `(delivery_id, reporter, timestamp)`                    |

Todos los temas de eventos utilizan los ayudantes centralizados de `shared_types::events`. Consulte el documento [Sistema de Eventos](../../architecture/event-system.md) para más detalles.

---

## Metadatos de la Entrega

Cada entrega incluye metadatos detallados:

```rust
pub struct DeliveryMetadata {
    pub delivery_id: u64,
    pub origin: String,              // Max 256 chars
    pub destination: String,         // Max 256 chars
    pub cargo_description: CargoDescriptor,
    pub created_at: u64,
    pub estimated_delivery: u64,
}

pub struct CargoDescriptor {
    pub weight_grams: u32,           // Max 1,000,000g (1,000 kg)
    pub category: CargoCategory,     // Documents, Electronics, Perishables, Clothing, General
    pub fragile: bool,
}
```

---

## Consideraciones de Seguridad

1. **Control de Acceso**: Las asignaciones de conductores y las transiciones de estado están estrictamente restringidas por rol (remitente, conductor, administrador).
2. **Validación de Estado**: Cada transición se valida contra la máquina de estados; las transiciones inválidas revierten con `InvalidState`.
3. **Acoplamiento con el Depósito en Garantía**: Los movimientos de fondos siempre pasan por el contrato de depósito en garantía — el contrato de entrega nunca retiene fondos directamente.
4. **Validación de Metadatos**: Las longitudes de origen/destino y el peso de la carga se validan en la creación para evitar spam o desbordamientos.

---

## Documentos Relacionados

- [Arquitectura del Contrato Inteligente](../../architecture/smart-contract-architecture.md)
- [Diseño del Depósito en Garantía](../../contract-design/escrow-design.md)
- [Sistema de Eventos](../../architecture/event-system.md)
- [ADR-004: Validación de Transición de Estado](../../ARCHITECTURE_DECISION_RECORDS.md)
- [ADR-010: Acoplamiento de la Máquina de Estados Entrega-Depósito en Garantía](../../ARCHITECTURE_DECISION_RECORDS.md)
