# FaniLab Documentation Translations

This document outlines the available translations of FaniLab documentation.

## Supported Languages

### English (en)
- [README.md](../README.md)
- [CONTRIBUTING.md](../CONTRIBUTING.md)

### French (fr)
- [README.md](fr/README.md) - Français
- Contributions welcome for additional translations

### Portuguese (pt)
- [README.md](pt/README.md) - Português
- Contributions welcome for additional translations

### Swahili (sw)
- [README.md](sw/README.md) - Kiswahili
- Contributions welcome for additional translations

### Simplified Chinese (zh-Hans)
- [UPGRADE_GUIDE.md](zh-Hans/UPGRADE_GUIDE.md) - 简体中文
- [smart-contract-architecture.md](zh-Hans/architecture/smart-contract-architecture.md) - 简体中文
- [event-system.md](zh-Hans/architecture/event-system.md) - 简体中文
- [escrow-design.md](zh-Hans/contract-design/escrow-design.md) - 简体中文
- Contributions welcome for additional translations

## Directory Structure

Translated documentation is organized by language code in the `docs/` directory:

```
docs/
├── README.md              # English (master)
├── CONTRIBUTING.md        # English (master)
├── fr/
│   └── README.md         # French translation
├── pt/
│   └── README.md         # Portuguese translation
├── sw/
    └── README.md         # Swahili translation
└── zh-Hans/
│   ├── UPGRADE_GUIDE.md                       # Simplified Chinese translation
│   ├── architecture/
│   │   ├── smart-contract-architecture.md    # Simplified Chinese translation
│   │   └── event-system.md                   # Simplified Chinese translation
│   └── contract-design/
│       └── escrow-design.md                   # Simplified Chinese translation
```

## Contributing Translations

We welcome community contributions for:
1. **Additional languages**: Spanish, Arabic, Mandarin, and others
2. **Additional documents**: Translating CONTRIBUTING.md, API.md, and other guides
3. **Translation improvements**: Feedback on existing translations

### Translation Guidelines

1. **Maintain accuracy**: Preserve technical terminology and keep the meaning intact
2. **Adapt for local context**: Adjust examples and references where appropriate for each market
3. **Consistency**: Use consistent terminology across all translated documents
4. **Test links**: Ensure all relative links point to correct documents
5. **Preserve formatting**: Keep all markdown formatting, code blocks, and structure

### How to Contribute a Translation

1. Fork the repository
2. Create a new directory under `docs/` with your language code (e.g., `docs/es/` for Spanish)
3. Translate the documentation files
4. Update this TRANSLATIONS.md file to list your new translation
5. Submit a pull request with your translation

Example PR title: `docs: add Spanish translation of README.md`

## Translation Status

| Language | README | CONTRIBUTING | Other Docs | Status |
|----------|--------|--------------|------------|--------|
| English  | ✅     | ✅           | ✅         | Complete |
| French   | ✅     | ❌           | ❌         | In Progress |
| Portuguese | ✅   | ❌           | ❌         | In Progress |
| Swahili  | ✅     | ❌           | ❌         | In Progress |
| Simplified Chinese (zh-Hans) | ❌ | ❌ | ✅ | In Progress |
| Spanish  | ❌     | ❌           | ❌         | Needed |
| Arabic   | ❌     | ❌           | ❌         | Needed |
| Mandarin | ❌     | ❌           | ✅         | In Progress |

## Language Selection

To read documentation in your preferred language, navigate to the appropriate directory:

- **French**: [Lire en Français](fr/README.md)
- **Portuguese**: [Ler em Português](pt/README.md)
- **Swahili**: [Soma kwa Kiswahili](sw/README.md)
- **Simplified Chinese**: [以简体中文阅读](zh-Hans/UPGRADE_GUIDE.md)
- **English**: [Read in English](../README.md)

## Notes on Translations

### Character Encoding
All translation files use UTF-8 encoding to support special characters and diacritics.

### Terminology
Technical terms are generally preserved in English where they are widely recognized:
- "Smart Contract" / "Contrat Intelligent" / "Contrato Inteligente" / "Mkataba Akili"
- "Escrow" / "Depot en Caution" / "Depósito em Caução" / "Uhifadhi"
- "Blockchain" / "Blockchain" / "Blockchain" / "Blockchain"

### Community Review
Translations are reviewed by native speakers when possible to ensure quality and accuracy.

## Feedback

If you notice issues with any translation:
1. Open a GitHub issue with the label `translation`
2. Specify the language and document
3. Describe the issue or suggest improvements

---

**Last Updated**: July 2026

We appreciate all contributions to making FaniLab documentation accessible to our global community!
