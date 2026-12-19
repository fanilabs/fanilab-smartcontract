# FaniLab-SmartContract 📦🔗

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](../../LICENSE)
[![Solidity](https://img.shields.io/badge/Solidity-0.8.20-blue.svg)](https://soliditylang.org/)
[![Hardhat](https://img.shields.io/badge/Hardhat-2.x-yellow.svg)](https://hardhat.org/)
[![Tests](https://img.shields.io/badge/tests-passing-brightgreen.svg)](#pruebas)

Un contrato inteligente de código abierto para la gestión de proyectos de investigación y financiación, construido con Solidity y Hardhat.

## 📖 Tabla de Contenidos

- [Descripción general del proyecto](#descripción-general-del-proyecto)
- [Características](#características)
- [Arquitectura](#arquitectura)
- [Primeros pasos](#primeros-pasos)
  - [Requisitos previos](#requisitos-previos)
  - [Instalación](#instalación)
  - [Configuración](#configuración)
- [Uso](#uso)
  - [Compilación](#compilación)
  - [Pruebas](#pruebas)
  - [Despliegue](#despliegue)
- [Contratos](#contratos)
- [Documentación](#documentación)
- [Contribución](#contribución)
- [Seguridad](#seguridad)
- [Licencia](#licencia)

## 🌍 Descripción general del proyecto

FaniLab-SmartContract es un conjunto de contratos inteligentes diseñados para facilitar la gestión transparente de proyectos de investigación, la asignación de fondos y el seguimiento de hitos en la cadena de bloques.

El proyecto tiene como objetivo proporcionar una infraestructura descentralizada y auditable para equipos de investigación, patrocinadores y revisores, garantizando que los fondos se liberen únicamente cuando se cumplan los hitos acordados.

## Características

- **Gestión de proyectos**: creación y seguimiento de proyectos de investigación en la cadena de bloques.
- **Financiación basada en hitos**: liberación de fondos condicionada al cumplimiento de hitos verificables.
- **Control de acceso**: roles y permisos gestionados mediante contratos inteligentes.
- **Transparencia**: todas las transacciones y estados quedan registrados de forma inmutable.
- **Auditabilidad**: historial completo de acciones para revisores y patrocinadores.

## Arquitectura

El proyecto está organizado en los siguientes directorios:

```text
.
├── contracts/          # Contratos inteligentes en Solidity
├── scripts/            # Scripts de despliegue e interacción
├── test/               # Pruebas unitarias e integración
├── docs/               # Documentación del proyecto
├── hardhat.config.js   # Configuración de Hardhat
└── package.json        # Dependencias y scripts
```

## Primeros pasos

### Requisitos previos

- [Node.js](https://nodejs.org/) (v18 o superior)
- [npm](https://www.npmjs.com/) o [yarn](https://yarnpkg.com/)
- [Git](https://git-scm.com/)

### Instalación

Clona el repositorio e instala las dependencias:

```bash
git clone https://github.com/FaniLab/FaniLab-SmartContract.git
cd FaniLab-SmartContract
npm install
```

### Configuración

Crea un archivo `.env` en la raíz del proyecto y define las variables necesarias:

```bash
cp .env.example .env
```

Edita `.env` con tus valores:

```text
PRIVATE_KEY=your_private_key
RPC_URL=https://your_rpc_url
```

## Uso

### Compilación

Compila los contratos inteligentes:

```bash
npx hardhat compile
```

### Pruebas

Ejecuta la suite de pruebas:

```bash
npx hardhat test
```

### Despliegue

Despliega los contratos en la red configurada:

```bash
npx hardhat run scripts/deploy.js --network <network-name>
```

## Contratos

| Contrato | Descripción |
| --- | --- |
| `ProjectRegistry` | Registro y gestión de proyectos de investigación. |
| `FundingManager` | Gestión de fondos y liberación basada en hitos. |
| `MilestoneTracker` | Seguimiento y verificación del cumplimiento de hitos. |

Para más detalles, consulta la [documentación de la API](../API.md).

## Documentación

- [API](../API.md)
- [Guía de traducciones](../TRANSLATIONS.md)
- [Guía de contribución](../../CONTRIBUTING.md)
- [Política de seguridad](../../SECURITY.md)

## Contribución

¡Las contribuciones son bienvenidas! Consulta la [guía de contribución](../../CONTRIBUTING.md) para obtener más información sobre cómo participar.

## Seguridad

Si descubres una vulnerabilidad de seguridad, sigue las instrucciones de la [política de seguridad](../../SECURITY.md).

## Licencia

Este proyecto está licenciado bajo la licencia MIT. Consulta el archivo [LICENSE](../../LICENSE) para más detalles.