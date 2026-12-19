# Códigos de Error

Esta página documenta los códigos de error utilizados en todos los contratos de FaniLab. Cada error tiene un código numérico único, un nombre de variante y una descripción que explica cuándo se produce y cómo resolverlo.

## Por qué existe este archivo

Los contratos de FaniLab devuelven errores mediante variantes de enumeración tipadas en lugar de cadenas de texto sin formato. Esto permite a los clientes, integradores y herramientas distinguir de forma fiable entre las distintas condiciones de fallo, y proporciona una referencia única para el diagnóstico de problemas en todos los contratos.

Cada código de error es estable: una vez asignado, un código nunca se reutiliza ni se reasigna a una condición diferente. Los clientes pueden basarse en los códigos numéricos para gestionar errores de forma programática.

## `FaniLabError` — compartido por los seis contratos (`shared_types`)

Todos los contratos de FaniLab importan y utilizan el mismo tipo `FaniLabError` definido en el paquete `shared_types`. Esto garantiza que los errores tengan la misma forma y los mismos códigos en todos los contratos, de modo que los clientes puedan gestionarlos de manera uniforme.

```rust
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum FaniLabError {
    // ...
}
```

### Códigos de error

| Código | Variante | Descripción |
|--------|----------|-------------|
| 1 | `Unauthorized` | El llamador no está autorizado para realizar esta operación. |
| 2 | `NotInitialized` | El contrato no ha sido inicializado. |
| 3 | `AlreadyInitialized` | El contrato ya ha sido inicializado. |
| 4 | `InvalidInput` | Uno o más parámetros de entrada no son válidos. |
| 5 | `NotFound` | No se encontró el recurso o registro solicitado. |
| 6 | `AlreadyExists` | El recurso o registro ya existe. |
| 7 | `InsufficientFunds` | La cuenta no dispone de fondos suficientes para completar la operación. |
| 8 | `InvalidState` | La operación no es válida en el estado actual del contrato. |
| 9 | `Paused` | El contrato está pausado y no acepta operaciones. |
| 10 | `Expired` | La operación o el recurso ha expirado. |

> **Nota:** Los nombres de variante, los códigos numéricos y los identificadores son literales del código fuente y no deben traducirse.

## Gestión de errores en los clientes

Al invocar un contrato, los clientes deben inspeccionar el código de error devuelto y asignarlo a la variante correspondiente de `FaniLabError`. Por ejemplo:

```rust
match error {
    FaniLabError::Unauthorized => { /* manejar autorización */ }
    FaniLabError::NotFound => { /* manejar recurso ausente */ }
    _ => { /* manejar otros errores */ }
}
```

## Recursos relacionados

- [Guía de traducciones](../TRANSLATIONS.md)
- [Referencia de la API](../API.md)
- [Guía de contribución](../CONTRIBUTING.md)
</｜｜DSML｜｜ parameter>
</｜｜DSML｜｜ invoke>
</｜｜DSML｜｜ calls>