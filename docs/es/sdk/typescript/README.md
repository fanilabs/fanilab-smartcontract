# SDK de TypeScript de FaniLab

El SDK de TypeScript de FaniLab te permite interactuar con la API de FaniLab desde aplicaciones TypeScript y JavaScript. Proporciona clientes tipados, gestión de autenticación y soporte para streaming de respuestas.

## Instalación

Instala el paquete usando npm:

```bash
npm install @fanilab/sdk
```

O con yarn:

```bash
yarn add @fanilab/sdk
```

## Inicio rápido

```typescript
import { FaniLab } from '@fanilab/sdk';

const client = new FaniLab({
  apiKey: process.env.FANILAB_API_KEY,
});

const response = await client.chat.completions.create({
  model: 'fanilab-1',
  messages: [
    { role: 'user', content: 'Hello, world!' },
  ],
});

console.log(response.choices[0].message.content);
```

## Soporte de entorno de ejecución

El SDK de TypeScript de FaniLab es compatible con los siguientes entornos de ejecución:

| Entorno de ejecución | Versión | Soporte |
| --- | --- | --- |
| Node.js | 18+ | ✅ Completo |
| Deno | 1.28+ | ✅ Completo |
| Bun | 1.0+ | ✅ Completo |
| Navegadores (modernos) | ES2020+ | ✅ Completo |
| Cloudflare Workers | — | ✅ Completo |
| Vercel Edge Runtime | — | ✅ Completo |

> **Nota:** Los entornos de ejecución deben admitir `fetch` de forma nativa. Para entornos más antiguos, proporciona un polyfill para `fetch`.

## Configuración

### Clave de API

Puedes pasar tu clave de API directamente o mediante una variable de entorno:

```typescript
const client = new FaniLab({
  apiKey: 'your-api-key',
});
```

### URL base

Para usar un punto de conexión personalizado:

```typescript
const client = new FaniLab({
  apiKey: process.env.FANILAB_API_KEY,
  baseURL: 'https://api.example.com/v1',
});
```

### Tiempo de espera y reintentos

```typescript
const client = new FaniLab({
  apiKey: process.env.FANILAB_API_KEY,
  timeout: 30000,
  maxRetries: 3,
});
```

## Streaming

El SDK admite respuestas en streaming:

```typescript
const stream = await client.chat.completions.create({
  model: 'fanilab-1',
  messages: [{ role: 'user', content: 'Tell me a story.' }],
  stream: true,
});

for await (const chunk of stream) {
  process.stdout.write(chunk.choices[0]?.delta?.content ?? '');
}
```

## Manejo de errores

```typescript
import { FaniLab, APIError } from '@fanilab/sdk';

try {
  const response = await client.chat.completions.create({
    model: 'fanilab-1',
    messages: [{ role: 'user', content: 'Hello!' }],
  });
} catch (error) {
  if (error instanceof APIError) {
    console.error(error.status, error.message);
  }
}
```

## Recursos adicionales

- [Documentación de la API](../../../api/README.md)
- [Guía de inicio rápido](../../../quickstart.md)
- [Ejemplos](../../../examples/README.md)

## Licencia

MIT