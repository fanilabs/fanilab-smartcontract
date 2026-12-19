# Diseño del Contrato de Depósito en Garantía (Escrow)

## Descripción General

El contrato de depósito en garantía (escrow) de Nova Rewards permite a los clientes bloquear fondos de tokens de forma segura hasta que se cumplan las condiciones acordadas. El contrato actúa como un intermediario de confianza entre un cliente (depositante) y un beneficiario (destinatario), garantizando que los fondos solo se liberen cuando se satisfagan las condiciones de liberación o se reembolsen cuando corresponda.

Características principales:

- **Depósitos con bloqueo de tiempo**: los fondos se bloquean hasta una fecha de liberación especificada.
- **Liberación controlada por el cliente**: el cliente puede liberar fondos anticipadamente al beneficiario.
- **Reembolso con autorización**: los reembolsos requieren autorización explícita y respetan una invariante de seguridad.
- **Modelo de comisiones**: se aplica una comisión de plataforma configurable sobre cada liberación.
- **Interacciones entre contratos**: se integra con el contrato de tokens y el contrato de recompensas.

## Ciclo de Vida del Depósito y Máquina de Estados

Cada depósito avanza a través de un ciclo de vida bien definido:

```
                    ┌─────────────┐
                    │   Created   │
                    └──────┬──────┘
                           │ create_escrow
                           ▼
                    ┌─────────────┐
              ┌─────│    Active   │─────┐
              │     └──────┬──────┘     │
   release_escrow         │        refund_escrow
              │           │             │
              ▼           │             ▼
       ┌─────────────┐    │      ┌─────────────┐
       │  Released   │    │      │  Refunded   │
       └─────────────┘    │      └─────────────┘
                          │
                    (expiración)
                          │
                          ▼
                    ┌─────────────┐
                    │   Expired   │
                    └─────────────┘
```

Estados:

| Estado | Descripción |
|--------|-------------|
| `Created` | El depósito se ha inicializado pero aún no está activo. |
| `Active` | Los fondos están bloqueados y el depósito puede liberarse o reembolsarse. |
| `Released` | Los fondos se han transferido al beneficiario (estado terminal). |
| `Refunded` | Los fondos se han devuelto al cliente (estado terminal). |
| `Expired` | El depósito superó su fecha de liberación sin acción (estado terminal). |

Transiciones:

- `Created → Active`: se produce al crear el depósito con `create_escrow`.
- `Active → Released`: se produce mediante `release_escrow`, ya sea por el cliente o por el beneficiario tras la expiración.
- `Active → Refunded`: se produce mediante `refund_escrow`, sujeto a la invariante de autorización de reembolso.
- `Active → Expired`: se produce cuando se alcanza la fecha de liberación sin liberación ni reembolso.

## Invariante de Autorización de Reembolso

Los reembolsos están protegidos por una invariante estricta: **un reembolso solo puede autorizarse si el depósito está en estado `Active` y la solicitud proviene del cliente o de un administrador autorizado**. Además, un depósito que ya ha sido liberado nunca puede reembolsarse.

Reglas de la invariante:

1. Solo el cliente original puede solicitar un reembolso.
2. Un administrador autorizado puede forzar un reembolso en casos de disputa.
3. El estado del depósito debe ser `Active`; los estados terminales (`Released`, `Refunded`, `Expired`) rechazan cualquier reembolso.
4. El importe reembolsado nunca puede superar el importe original depositado.

Si se viola alguna de estas condiciones, el contrato devuelve un error y no modifica el estado.

## Estructura del Registro de Depósito

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum EscrowStatus {
    Created,
    Active,
    Released,
    Refunded,
    Expired,
}

#[derive(Clone, Debug)]
pub struct EscrowRecord {
    pub id: u64,
    pub client: Address,
    pub beneficiary: Address,
    pub token: Address,
    pub amount: i128,
    pub fee: i128,
    pub release_time: u64,
    pub created_at: u64,
    pub status: EscrowStatus,
    pub memo: String,
}
```

Campos:

- `id`: identificador único del depósito.
- `client`: dirección que financió el depósito.
- `beneficiary`: dirección que recibirá los fondos al liberarse.
- `token`: dirección del contrato de token depositado.
- `amount`: cantidad total de tokens bloqueados.
- `fee`: comisión de plataforma calculada en el momento de la liberación.
- `release_time`: marca de tiempo (segundos Unix) a partir de la cual se permite la liberación.
- `created_at`: marca de tiempo de creación del depósito.
- `status`: estado actual en la máquina de estados.
- `memo`: nota opcional proporcionada por el cliente.

## Funciones Principales

```rust
pub fn create_escrow(
    env: Env,
    client: Address,
    beneficiary: Address,
    token: Address,
    amount: i128,
    release_time: u64,
    memo: String,
) -> Result<u64, EscrowError>

pub fn release_escrow(
    env: Env,
    escrow_id: u64,
    caller: Address,
) -> Result<(), EscrowError>

pub fn refund_escrow(
    env: Env,
    escrow_id: u64,
    caller: Address,
) -> Result<(), EscrowError>

pub fn get_escrow(
    env: Env,
    escrow_id: u64,
) -> Result<EscrowRecord, EscrowError>

pub fn list_escrows_by_client(
    env: Env,
    client: Address,
) -> Vec<u64>
```

Comportamiento:

- `create_escrow`: valida el importe y la fecha de liberación, transfiere los tokens del cliente al contrato y almacena un nuevo `EscrowRecord` en estado `Active`.
- `release_escrow`: verifica que el llamador sea el cliente o el beneficiario (tras `release_time`), calcula la comisión, transfiere el neto al beneficiario y marca el depósito como `Released`.
- `refund_escrow`: aplica la invariante de autorización de reembolso, devuelve el importe completo al cliente y marca el depósito como `Refunded`.
- `get_escrow`: devuelve el registro del depósito o `EscrowError::NotFound`.
- `list_escrows_by_client`: devuelve todos los identificadores de depósito asociados a un cliente.

## Modelo de Comisiones

Se aplica una comisión de plataforma sobre cada liberación exitosa. La comisión se calcula como un porcentaje del importe depositado, configurable por el administrador del contrato.

- La comisión se deduce del importe liberado al beneficiario.
- La comisión se transfiere a la tesorería de la plataforma.
- Los reembolsos **no** incurren en comisión.
- La comisión se redondea hacia abajo al entero más cercano.

Fórmula:

```
fee = (amount * fee_bps) / 10_000
net_to_beneficiary = amount - fee
```

Donde `fee_bps` es la comisión expresada en puntos básicos (por ejemplo, `250` = 2,5 %).

## Interacciones entre Contratos

El contrato de depósito interactúa con otros contratos del ecosistema Nova Rewards:

- **Contrato de tokens**: utilizado para transferir tokens del cliente al contrato en la creación, y del contrato al beneficiario o al cliente en la liberación o el reembolso.
- **Contrato de recompensas**: notificado cuando se completa una liberación para registrar la actividad y emitir recompensas correspondientes.
- **Tesorería de la plataforma**: recibe las comisiones acumuladas por liberaciones.

Todas las llamadas entre contratos se realizan mediante la interfaz de cliente generada por Soroban y propagan los errores al llamador.

## Eventos

El contrato emite los siguientes eventos:

| Evento | Datos | Descripción |
|--------|-------|-------------|
| `escrow_created` | `(id, client, beneficiary, amount)` | Se emite al crear un depósito. |
| `escrow_released` | `(id, beneficiary, net_amount, fee)` | Se emite al liberar fondos. |
| `escrow_refunded` | `(id, client, amount)` | Se emite al reembolsar fondos. |
| `escrow_expired` | `(id)` | Se emite cuando un depósito expira. |

Los eventos permiten a los indexadores y a las interfaces de usuario seguir el ciclo de vida de cada depósito sin consultar el estado del contrato.

## Consideraciones de Seguridad

- **Autorización**: todas las funciones que modifican el estado requieren `Address::require_auth` sobre el llamador correspondiente.
- **Reentrancia**: las transferencias de tokens se realizan después de actualizar el estado del depósito para evitar ataques de reentrancia.
- **Desbordamiento aritmético**: los cálculos de importes y comisiones utilizan aritmética comprobada y devuelven `EscrowError::Overflow` en caso de desbordamiento.
- **Invariante de reembolso**: la invariante de autorización de reembolso se aplica en cada llamada a `refund_escrow`; no existe ninguna ruta que permita reembolsar un depósito liberado.
- **Manipulación de tiempo**: las comparaciones de `release_time` utilizan la marca de tiempo del entorno del ledger; los llamadores no pueden falsificar el tiempo.
- **Validación de direcciones**: se rechazan direcciones de cliente y beneficiario iguales o nulas mediante `EscrowError::InvalidAddress`.
- **Límites de importe**: los importes deben ser positivos y estar dentro de los límites configurados; de lo contrario se devuelve `EscrowError::InvalidAmount`.

## Errores

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum EscrowError {
    NotFound,
    InvalidAmount,
    InvalidAddress,
    InvalidReleaseTime,
    Unauthorized,
    InvalidStatus,
    Overflow,
    TokenTransferFailed,
}
```

- `NotFound`: el depósito solicitado no existe.
- `InvalidAmount`: el importe es cero, negativo o supera el límite permitido.
- `InvalidAddress`: la dirección del cliente o del beneficiario no es válida.
- `InvalidReleaseTime`: la fecha de liberación es anterior al momento actual.
- `Unauthorized`: el llamador no está autorizado para realizar la acción.
- `InvalidStatus`: la acción no es válida para el estado actual del depósito.
- `Overflow`: se produjo un desbordamiento aritmético.
- `TokenTransferFailed`: la transferencia de tokens subyacente falló.

## Documentación Relacionada

- [Guía de traducciones](../../TRANSLATIONS.md)
- [Diseño del contrato de recompensas](./rewards-design.md)
- [Descripción general de la arquitectura](../../architecture.md)