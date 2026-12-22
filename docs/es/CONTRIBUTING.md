# Contribuir

¡Gracias por tu interés en contribuir a este proyecto! Este documento describe cómo puedes ayudar.

## Reportar vulnerabilidades de seguridad

Si descubres una vulnerabilidad de seguridad, **no** abras un issue público. En su lugar, repórtala de forma privada a través de los mecanismos de reporte de seguridad del repositorio (por ejemplo, las alertas de seguridad de GitHub o el contacto indicado en `SECURITY.md`, si existe). Incluye tantos detalles como sea posible: una descripción de la vulnerabilidad, los pasos para reproducirla y cualquier impacto potencial. Nos esforzaremos por responder lo antes posible y mantenerte informado sobre el progreso hacia una solución.

## Reportar errores y solicitar funcionalidades

Antes de abrir un nuevo issue, busca en los issues existentes para evitar duplicados.

Al reportar un error, incluye:

- Una descripción clara y concisa del problema.
- Los pasos para reproducirlo.
- El comportamiento esperado frente al comportamiento observado.
- Tu entorno (versión de Rust, sistema operativo, etc.).

Al solicitar una funcionalidad, describe el problema que intentas resolver y, si es posible, cómo imaginas la solución.

## Proponer cambios

1. Haz un fork del repositorio y crea una rama para tu cambio.
2. Realiza tus cambios siguiendo el estilo del código existente.
3. Asegúrate de que todas las pruebas pasen y de que el código compile.
4. Ejecuta el flujo de trabajo de lint local (ver más abajo) antes de enviar tu cambio.
5. Abre un pull request con una descripción clara de lo que cambia y por qué.

### MSRV

El proyecto mantiene una versión mínima soportada de Rust (MSRV), declarada en el campo `rust-version` de `Cargo.toml`. Los cambios no deben aumentar la MSRV sin una discusión previa. Asegúrate de que tu código compile con la MSRV declarada.

### Política de publicación en Cargo

Los paquetes de este repositorio no se publican en crates.io. Los manifiestos incluyen `publish = false` para evitar publicaciones accidentales. No elimines esta configuración.

### Flujo de trabajo de lint local

Antes de enviar un pull request, ejecuta las comprobaciones de lint localmente. En Unix, usa el `Makefile`:

```sh
make lint
```

En Windows, usa `Makefile.windows`:

```sh
make -f Makefile.windows lint
```

Si tu cambio afecta al objetivo WebAssembly, asegúrate de que el objetivo esté instalado:

```sh
rustup target add wasm32v1-none
```

## Preguntas

Si tienes preguntas sobre el proyecto o sobre cómo contribuir, abre un issue o consulta los canales de comunicación indicados en el `README.md`.