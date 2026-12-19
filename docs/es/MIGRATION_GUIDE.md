# Guía de Migración de Contratos

Esta guía explica cómo migrar contratos inteligentes Soroban existentes a nuevas versiones de la biblioteca de contratos, cubriendo patrones de migración comunes y las mejores prácticas para actualizaciones seguras.

## Descripción general

A medida que la biblioteca de contratos evoluciona, los contratos existentes pueden necesitar actualizarse para aprovechar nuevas características, correcciones de errores o cambios de API. Esta guía cubre:

- **Patrones de migración**: enfoques comunes para actualizar contratos existentes
- **Compatibilidad de versiones**: cómo manejar cambios de API entre versiones
- **Estrategias de almacenamiento**: cómo migrar datos almacenados de forma segura
- **Pruebas**: cómo verificar que las migraciones funcionan correctamente

> **Nota**: Antes de migrar, revise siempre la [Guía de actualización](../UPGRADE_GUIDE.md) para obtener instrucciones específicas de cada versión.

## Patrón de migración

### 1. Identificar cambios incompatibles

Antes de migrar, identifique qué cambios afectan a su contrato:

```rust
// Antes: API antigua
let result = contract.old_function(param1, param2);

// Después: API nueva
let result = contract.new_function(param1, param2, param3);
```

Revise las notas de la versión y la [Guía de actualización](../UPGRADE_GUIDE.md) para identificar cambios incompatibles.

### 2. Actualizar dependencias

Actualice la versión de la biblioteca de contratos en su `Cargo.toml`:

```toml
[dependencies]
soroban-sdk = "21.0.0"
```

### 3. Migrar el código del contrato

Actualice las llamadas a la API para que coincidan con la nueva versión:

```rust
use soroban_sdk::{contract, contractimpl, Env, Symbol};

#[contract]
pub struct MyContract;

#[contractimpl]
impl MyContract {
    pub fn new_function(env: Env, param1: Symbol, param2: u32, param3: bool) -> u32 {
        // Implementación actualizada
        param2
    }
}
```

### 4. Migrar el almacenamiento

Si la estructura de almacenamiento cambió, implemente una función de migración:

```rust
pub fn migrate(env: Env) {
    // Leer datos antiguos
    let old_data: OldStruct = env.storage().persistent().get(&OLD_KEY).unwrap();

    // Convertir a la nueva estructura
    let new_data = NewStruct {
        field1: old_data.field1,
        field2: old_data.field2.into(),
    };

    // Guardar datos nuevos
    env.storage().persistent().set(&NEW_KEY, &new_data);

    // Eliminar datos antiguos
    env.storage().persistent().remove(&OLD_KEY);
}
```

### 5. Probar la migración

Escriba pruebas que verifiquen que la migración preserva los datos y el comportamiento:

```rust
#[test]
fn test_migration() {
    let env = Env::default();
    let contract_id = env.register_contract(None, MyContract);
    let client = MyContractClient::new(&env, &contract_id);

    // Configurar datos antiguos
    env.as_contract(&contract_id, || {
        env.storage().persistent().set(&OLD_KEY, &old_data);
    });

    // Ejecutar migración
    client.migrate();

    // Verificar datos nuevos
    env.as_contract(&contract_id, || {
        let new_data: NewStruct = env.storage().persistent().get(&NEW_KEY).unwrap();
        assert_eq!(new_data.field1, old_data.field1);
    });
}
```

## Mejores prácticas

- **Mantenga las migraciones idempotentes**: ejecutar la migración varias veces no debe corromper los datos
- **Use control de versiones**: almacene un número de versión para rastrear el estado de la migración
- **Pruebe exhaustivamente**: pruebe las migraciones con datos realistas y casos límite
- **Documente los cambios**: registre qué cambió y por qué en las notas de la versión

## Recursos adicionales

- [Guía de actualización](../UPGRADE_GUIDE.md)
- [Documentación de la biblioteca de contratos](https://docs.rs/soroban-sdk)
- [Guía de pruebas](../TESTING.md)