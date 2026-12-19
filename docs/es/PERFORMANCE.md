# Guía de Optimización del Rendimiento

Esta guía cubre técnicas para optimizar el rendimiento de contratos inteligentes Soroban en Stellar. Aprenderás a medir el uso de recursos, identificar cuellos de botella y aplicar optimizaciones efectivas.

## Descripción general

Los contratos inteligentes en Soroban se ejecutan en un entorno con recursos limitados. Cada operación consume recursos que se miden y cobran en forma de tarifas. Optimizar el rendimiento no solo reduce los costos para los usuarios, sino que también permite que los contratos realicen operaciones más complejas dentro de los límites de recursos de la red.

Los objetivos principales de la optimización del rendimiento son:

- **Reducir el consumo de CPU**: minimizar el tiempo de ejecución de las operaciones del contrato.
- **Reducir el uso de memoria**: limitar la cantidad de memoria asignada durante la ejecución.
- **Reducir el tamaño del código**: mantener el tamaño del contrato compilado lo más pequeño posible.
- **Minimizar las lecturas y escrituras de almacenamiento**: el acceso al almacenamiento es una de las operaciones más costosas.
- **Reducir el tamaño de los datos serializados**: los datos que se envían entre el host y el contrato deben serializarse.

## Modelo de recursos de Soroban

Soroban mide el uso de recursos en varias dimensiones. Comprender este modelo es fundamental para optimizar de manera efectiva.

### Recursos medidos

| Recurso | Descripción |
| --- | --- |
| CPU | Instrucciones ejecutadas por el contrato y el host. |
| Memoria | Memoria asignada durante la ejecución del contrato. |
| Tamaño del código | Tamaño del binario Wasm del contrato. |
| Entradas de almacenamiento | Número de entradas de almacenamiento leídas o escritas. |
| Tamaño de datos | Bytes de datos leídos o escritos en el almacenamiento. |
| Eventos | Número y tamaño de los eventos emitidos. |

### Límites de recursos

Cada transacción tiene límites máximos de recursos. Si un contrato excede estos límites, la transacción falla. Los límites se aplican tanto por transacción como por operación individual.

### Costos de recursos

Los recursos se convierten en tarifas mediante un modelo de precios. Las operaciones más costosas, como el acceso al almacenamiento, tienen un precio proporcionalmente mayor. El costo total de una transacción es la suma de los costos de todos los recursos consumidos.

### Presupuesto de recursos

Antes de ejecutar un contrato, el host establece un presupuesto de recursos. El contrato puede consultar el presupuesto restante y debe operar dentro de él. Si el presupuesto se agota, la ejecución se detiene.

## Medición del rendimiento

Antes de optimizar, debes medir. Soroban proporciona varias herramientas para medir el uso de recursos.

### Uso de `Env::cost_input`

Puedes consultar el costo de las operaciones individuales durante la ejecución:

```rust
use soroban_sdk::{Env, Symbol};

pub fn measure(env: Env) {
    let cost = env.cost_input();
    // Inspecciona el costo de las operaciones
}
```

### Pruebas de recursos

El SDK de Soroban incluye utilidades de prueba que informan sobre el uso de recursos:

```rust
#[test]
fn test_resource_usage() {
    let env = Env::default();
    // Ejecuta el contrato y mide los recursos
}
```

### Perfilado

Para un análisis más detallado, puedes usar herramientas de perfilado externas junto con el registro del host. Habilita el registro detallado para observar las operaciones individuales y sus costos.

## Técnicas de optimización

### Optimización del almacenamiento

El acceso al almacenamiento es la operación más costosa en Soroban. Aplica estas estrategias:

- **Agrupa las lecturas y escrituras**: reduce el número de viajes de ida y vuelta al almacenamiento.
- **Almacena datos relacionados juntos**: combina campos relacionados en una sola estructura para reducir el número de entradas.
- **Evita escrituras innecesarias**: solo escribe en el almacenamiento cuando los datos hayan cambiado realmente.
- **Usa el almacenamiento temporal cuando sea apropiado**: los datos temporales tienen un costo menor que los persistentes.
- **Elimina datos obsoletos**: libera entradas de almacenamiento que ya no se necesitan.

Ejemplo de agrupación de datos relacionados:

```rust
use soroban_sdk::{contracttype, Address, Env};

#[contracttype]
pub struct AccountInfo {
    pub owner: Address,
    pub balance: i128,
    pub nonce: u64,
}

pub fn update_account(env: Env, key: u32, info: AccountInfo) {
    env.storage().persistent().set(&key, &info);
}
```

### Optimización de la serialización

La serialización de datos entre el host y el contrato consume CPU y memoria. Considera lo siguiente:

- **Usa tipos compactos**: prefiere tipos con representaciones pequeñas, como `u32` en lugar de `u64` cuando sea posible.
- **Evita estructuras profundamente anidadas**: las estructuras planas se serializan más rápido.
- **Minimiza el tamaño de los vectores y mapas**: solo incluye los datos necesarios.
- **Reutiliza los datos deserializados**: evita deserializar los mismos datos varias veces.

### Optimización de la CPU

- **Evita bucles innecesarios**: revisa los algoritmos para detectar complejidades innecesarias.
- **Usa operaciones integradas**: las operaciones nativas del SDK suelen ser más eficientes que las implementaciones manuales.
- **Reduce las llamadas entre contratos**: cada llamada entre contratos tiene una sobrecarga significativa.
- **Evita la asignación innecesaria**: reutiliza los búferes y las estructuras cuando sea posible.

### Optimización del tamaño del código

Un binario Wasm más pequeño se carga más rápido y consume menos recursos:

- **Elimina el código no utilizado**: usa las funciones de eliminación de código muerto del compilador.
- **Evita dependencias innecesarias**: cada dependencia aumenta el tamaño del binario.
- **Usa la optimización de liberación**: compila con optimizaciones de liberación habilitadas.
- **Considera la división de contratos**: si un contrato es demasiado grande, divídelo en varios contratos.

Configuración recomendada en `Cargo.toml`:

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

### Optimización de eventos

Los eventos consumen recursos y se almacenan en la cadena:

- **Emite solo eventos necesarios**: evita emitir eventos con fines de depuración en producción.
- **Mantén los eventos pequeños**: incluye solo los datos esenciales.
- **Agrupa eventos relacionados**: reduce el número de eventos emitidos.

## Mejores prácticas

### Diseño del contrato

- **Diseña pensando en el almacenamiento**: planifica la estructura de datos antes de escribir el código.
- **Limita el estado del contrato**: mantén el estado mínimo necesario.
- **Usa tipos de datos apropiados**: elige los tipos que mejor se adapten a tus datos.

### Pruebas y monitoreo

- **Mide el uso de recursos en las pruebas**: incluye aserciones sobre el uso de recursos en tus pruebas unitarias.
- **Establece presupuestos de recursos**: define límites máximos aceptables para cada operación.
- **Monitorea en producción**: observa el uso de recursos de los contratos desplegados.

### Patrones comunes

- **Almacenamiento en caché**: almacena en caché los datos leídos con frecuencia dentro de una sola ejecución.
- **Procesamiento por lotes**: agrupa las operaciones relacionadas para reducir la sobrecarga.
- **Paginación**: divide las operaciones grandes en fragmentos más pequeños.

## Herramientas

### SDK de Soroban

El SDK de Soroban proporciona utilidades para medir y optimizar el rendimiento:

```rust
use soroban_sdk::Env;

pub fn check_budget(env: Env) {
    let budget = env.budget();
    // Consulta el presupuesto de recursos
}
```

### CLI de Stellar

La CLI de Stellar incluye comandos para compilar y optimizar contratos:

```bash
stellar contract build
stellar contract optimize --wasm target/wasm32-unknown-unknown/release/my_contract.wasm
```

### Herramientas de perfilado

- **`wasm-opt`**: optimiza los binarios Wasm para reducir el tamaño y mejorar el rendimiento.
- **`twiggy`**: analiza el tamaño de los binarios Wasm e identifica las secciones más grandes.
- **Herramientas de perfilado de CPU**: perfilan la ejecución del contrato para identificar las funciones más costosas.

## Resumen

La optimización del rendimiento en Soroban requiere comprender el modelo de recursos y medir el uso real. Las áreas clave de optimización son:

1. **Almacenamiento**: minimiza las lecturas y escrituras y agrupa los datos relacionados.
2. **Serialización**: usa tipos compactos y evita estructuras profundamente anidadas.
3. **CPU**: evita bucles innecesarios y reduce las llamadas entre contratos.
4. **Tamaño del código**: elimina el código no utilizado y usa optimizaciones de liberación.
5. **Eventos**: emite solo eventos necesarios y mantenlos pequeños.

Mide siempre antes y después de optimizar para verificar que los cambios tengan el efecto deseado.