# Monitoreo y Observabilidad

Esta guía cubre el monitoreo y la observabilidad de la aplicación, incluyendo métricas clave, verificaciones de salud, registro de eventos y alertas.

## Descripción general

La aplicación expone métricas, verificaciones de salud y eventos estructurados para permitir el monitoreo en producción. El monitoreo se divide en tres áreas:

- **Métricas**: contadores, medidores e histogramas expuestos en formato Prometheus.
- **Verificaciones de salud**: endpoints de sondeo para determinar si la aplicación está activa y lista.
- **Eventos**: registros estructurados y temas de eventos para auditoría y depuración.

## Métricas clave

Las siguientes métricas se exponen en el endpoint `/metrics`:

| Métrica | Tipo | Descripción |
| --- | --- | --- |
| `http_requests_total` | Contador | Número total de solicitudes HTTP recibidas, etiquetadas por método, ruta y código de estado. |
| `http_request_duration_seconds` | Histograma | Duración de las solicitudes HTTP en segundos. |
| `http_requests_in_flight` | Medidor | Número de solicitudes HTTP actualmente en curso. |
| `db_queries_total` | Contador | Número total de consultas a la base de datos, etiquetadas por operación y resultado. |
| `db_query_duration_seconds` | Histograma | Duración de las consultas a la base de datos en segundos. |
| `cache_hits_total` | Contador | Número total de aciertos de caché. |
| `cache_misses_total` | Contador | Número total de fallos de caché. |
| `background_jobs_total` | Contador | Número total de trabajos en segundo plano procesados, etiquetados por estado. |
| `background_job_duration_seconds` | Histograma | Duración de los trabajos en segundo plano en segundos. |
| `errors_total` | Contador | Número total de errores, etiquetados por tipo y componente. |

### Consultas de ejemplo

Puedes consultar las métricas con `curl`:

```bash
curl -s http://localhost:8080/metrics | grep http_requests_total
```

Para calcular la tasa de solicitudes por segundo durante los últimos 5 minutos en Prometheus:

```promql
rate(http_requests_total[5m])
```

Para calcular la latencia p95 de las solicitudes HTTP:

```promql
histogram_quantile(0.95, rate(http_request_duration_seconds_bucket[5m]))
```

## Verificaciones de salud

La aplicación expone dos endpoints de verificación de salud:

- `GET /healthz`: verificación de actividad (liveness). Devuelve `200 OK` si el proceso está en ejecución.
- `GET /readyz`: verificación de disponibilidad (readiness). Devuelve `200 OK` si la aplicación puede atender tráfico (por ejemplo, si la base de datos es accesible).

Ejemplo:

```bash
curl -i http://localhost:8080/healthz
curl -i http://localhost:8080/readyz
```

Una respuesta exitosa tiene el siguiente aspecto:

```json
{
  "status": "ok",
  "checks": {
    "database": "ok",
    "cache": "ok"
  }
}
```

## Registro de eventos

Los eventos estructurados se emiten en formato JSON. Cada evento incluye una marca de tiempo, un nivel, un mensaje y campos de contexto adicionales.

Los temas de eventos publicados por la aplicación son:

- `app.request.completed`
- `app.request.failed`
- `app.job.started`
- `app.job.completed`
- `app.job.failed`
- `app.user.created`
- `app.user.deleted`

Ejemplo de un evento registrado:

```json
{
  "timestamp": "2024-01-15T10:30:00Z",
  "level": "info",
  "message": "request completed",
  "topic": "app.request.completed",
  "method": "GET",
  "path": "/api/users",
  "status": 200,
  "duration_ms": 12
}
```

## Alertas

Las siguientes alertas están configuradas y deben revisarse cuando se activen:

| Alerta | Condición | Severidad | Descripción |
| --- | --- | --- | --- |
| `HighErrorRate` | Tasa de errores 5xx superior al 5 % durante 5 minutos | Crítica | Se están produciendo demasiados errores del servidor. |
| `HighLatency` | Latencia p95 superior a 1 segundo durante 10 minutos | Advertencia | Las solicitudes están tardando más de lo esperado. |
| `DatabaseDown` | La verificación de base de datos falla durante 1 minuto | Crítica | La base de datos no es accesible. |
| `HighMemoryUsage` | Uso de memoria superior al 90 % durante 15 minutos | Advertencia | El proceso está consumiendo una cantidad inusual de memoria. |
| `JobFailureRate` | Tasa de fallos de trabajos superior al 10 % durante 15 minutos | Advertencia | Los trabajos en segundo plano están fallando con frecuencia. |
| `DiskSpaceLow` | Espacio libre en disco inferior al 10 % | Crítica | El espacio en disco se está agotando. |

### Respuesta a alertas

1. Confirma la alerta en el sistema de alertas.
2. Revisa los paneles de métricas y los registros para identificar la causa raíz.
3. Consulta la [guía de solución de problemas](../TROUBLESHOOTING.md) si es necesario.
4. Documenta el incidente y la resolución.

## Paneles

Los paneles recomendados deben incluir:

- **Solicitudes**: tasa de solicitudes, tasa de errores y latencia (p50, p95, p99).
- **Base de datos**: tasa de consultas, latencia de consultas y tasa de errores.
- **Caché**: tasa de aciertos y tasa de fallos.
- **Trabajos en segundo plano**: trabajos procesados, tasa de fallos y duración.
- **Recursos**: uso de CPU, memoria y disco.

## Buenas prácticas

- Usa etiquetas con cardinalidad baja para evitar la explosión de métricas.
- No incluyas información de identificación personal en las etiquetas ni en los mensajes de registro.
- Configura alertas basadas en síntomas (tasa de errores, latencia) en lugar de causas.
- Revisa las alertas periódicamente para reducir el ruido.
- Mantén los paneles alineados con los objetivos de nivel de servicio (SLO).

## Lecturas adicionales

- [Guía de solución de problemas](../TROUBLESHOOTING.md)
- [Guía de configuración](../CONFIGURATION.md)
- [Guía de despliegue](../DEPLOYMENT.md)
- [Índice de traducciones](../TRANSLATIONS.md)