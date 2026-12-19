# Política de dependencias del SDK de TypeScript

Este documento describe las dependencias que el SDK de TypeScript puede aceptar, cómo se consumen los módulos y qué runtimes son compatibles.

## Runtimes compatibles

El SDK de TypeScript debe ejecutarse en los siguientes runtimes:

- Node.js 18 y versiones posteriores
- Navegadores modernos compatibles con ES2020
- Deno 1.30 y versiones posteriores
- Bun 1.0 y versiones posteriores

El SDK no debe depender de APIs específicas de un runtime que no estén disponibles en todos los runtimes compatibles. Cuando sea necesario usar una API específica del runtime, debe aislarse detrás de una comprobación de capacidades y proporcionarse una alternativa.

## Modos de consumo de módulos compatibles

El SDK se publica como un paquete ESM. Los consumidores deben poder importarlo de las siguientes formas:

```ts
import { createClient } from "@example/sdk";
```

```ts
const { createClient } = await import("@example/sdk");
```

```ts
import { createClient } from "@example/sdk";
```

El SDK no debe depender de la resolución de módulos específica de un bundler. Los imports deben usar rutas relativas explícitas con extensiones de archivo cuando se importen módulos internos.

## Dependencias de runtime

Las dependencias de runtime deben cumplir los siguientes criterios:

- Tener una licencia compatible con la licencia del SDK.
- Estar mantenidas activamente.
- Tener un tamaño de paquete razonable.
- No requerir binarios nativos, salvo que exista una alternativa en JavaScript puro.
- No introducir APIs globales ni modificar el prototipo de objetos integrados.

Las dependencias de runtime deben declararse en el campo `dependencies` de `package.json`.

## Dependencias de desarrollo

Las dependencias de desarrollo pueden incluir herramientas de compilación, pruebas y linting. Deben declararse en el campo `devDependencies` de `package.json` y no deben incluirse en el paquete publicado.

## Dependencias entre pares

Las dependencias entre pares deben usarse cuando el SDK requiera que el consumidor proporcione una versión específica de una biblioteca. Deben declararse en el campo `peerDependencies` de `package.json` y documentarse en el README del paquete.

## Actualizaciones de dependencias

Las dependencias deben actualizarse de forma periódica. Las actualizaciones de parches y menores deben revisarse semanalmente, y las actualizaciones mayores deben revisarse antes de cada versión principal del SDK.

## Auditoría de seguridad

Todas las dependencias deben auditarse en busca de vulnerabilidades conocidas antes de cada versión. Las vulnerabilidades críticas o altas deben resolverse antes de publicar una nueva versión.

## Véase también

- [Guía de traducciones](../TRANSLATIONS.md)
- [Política de dependencias del SDK de TypeScript](../SDK_DEPENDENCY_POLICY.md)