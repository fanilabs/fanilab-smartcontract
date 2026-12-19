# FaniLab-SmartContract 📦🔗

> **FaniLab** هي منصة لوجستية وضمان مالي (escrow) مدعومة بتقنية البلوكشين، مصممة لربط الأفراد والشركات الذين يحتاجون إلى نقل البضائع بمزودي النقل المتاحين. يحتوي هذا المستودع على عقود Stellar Soroban الذكية التي تُشغِّل نظام الضمان المالي القائم على البلوكشين والمستخدَم من قِبل المنصة اللوجستية.

---

## 📖 جدول المحتويات
- [نظرة عامة على المشروع](#-نظرة-عامة-على-المشروع)
- [المشكلة الأساسية](#-المشكلة-الأساسية)
- [الحل](#-الحل)
- [كيف يعمل (نموذج الدفع بالضمان المالي)](#-كيف-يعمل-نموذج-الدفع-بالضمان-المالي)
- [فوائد الشمول المالي](#-فوائد-الشمول-المالي)
- [السوق المستهدف](#-السوق-المستهدف)
- [نموذج الإيرادات](#-نموذج-الإيرادات)
- [بنية العقد الذكي](#-بنية-العقد-الذكي)
- [حزمة التقنيات](#-حزمة-التقنيات)
- [ميزات المنصة](#-ميزات-المنصة)
- [مراحل التطوير](#-مراحل-التطوير)
- [بنية المستودع](#-بنية-المستودع)
- [تعليمات التثبيت](#-تعليمات-التثبيت)
- [تعليمات نشر العقد](#-تعليمات-نشر-العقد)
- [متغيرات البيئة](#-متغيرات-البيئة)
- [خط أنابيب CI/CD](#-خط-أنابيب-cicd)
- [إرشادات المساهمة](#-إرشادات-المساهمة)
- [الترخيص](#-الترخيص)

---

## 🌍 نظرة عامة على المشروع

يتكون FaniLab من ثلاثة مستودعات رئيسية:
1. **FaniLab-Frontend**: حزمة التقنيات: Next.js + TypeScript + TailwindCSS
2. **FaniLab-Backend**: حزمة التقنيات: Node.js + Express.js + TypeScript + MongoDB
3. **FaniLab-SmartContract** *(هذا المستودع)*: حزمة التقنيات: Stellar Soroban + Rust

يُشغِّل مستودع العقود الذكية **نظام الضمان المالي القائم على البلوكشين** الذي تستخدمه المنصة اللوجستية.

## ⚠️ المشكلة الأساسية

غالبًا ما تعاني شبكات اللوجستيات والتوصيل التقليدية من:
- غياب الثقة بين المرسلين وسائقي التوصيل المستقلين.
- رسوم مرتفعة وتسويات متأخرة للسائقين.
- استغلال غير فعّال لأصول النقل الحالية.
- صعوبات تواجه المشغّلين الصغار في الوصول إلى اقتصادات اللوجستيات العالمية أو العابرة للحدود.

## 💡 الحل

يُنشئ FaniLab **اقتصادًا لوجستيًا لامركزيًا مشتركًا** من خلال السماح لأصول النقل الحالية بالمشاركة بأمان في عمليات التوصيل. ويشمل مزودو النقل:
- سائقي الدراجات النارية للتوصيل
- وكلاء البريد السريع
- سائقي الشاحنات الصغيرة (Van)
- مشغّلي الشاحنات
- ملّاك وسائل النقل المستقلين

من خلال الاستفادة من **عقود الضمان المالي الذكية القائمة على البلوكشين**، يحمي FaniLab كلًا من المرسلين ووكلاء التوصيل، مما يضمن نقل البضائع بأمان وتسوية المدفوعات فورًا عند تأكيد التسليم.

## 🔄 كيف يعمل (نموذج الدفع بالضمان المالي)

يضمن FaniLab **معاملات لوجستية لا تتطلب ثقة مسبقة** من خلال سير العمل التالي:

1. **ينشئ العميل طلب توصيل**: يبدأ المرسل أمر توصيل.
2. **يُحجز الدفع في الضمان المالي**: يحتفظ العقد الذكي بالدفعة بأمان.
3. **يقبل السائق التوصيل**: يتم تعيين سائق للمهمة.
4. **يتم نقل البضائع**: يُنجز السائق عملية النقل اللوجستي.
5. **يؤكد المستلم التسليم**: يتحقق المستلم من وصول البضائع.
6. **يُفرج عقد الضمان المالي عن الدفعة للسائق**: تسوية فورية على شبكة Stellar.

## 🤝 فوائد الشمول المالي

صُممت المنصة لتمكين الأفراد والشركات الصغيرة، مما يتيح لـ:
- **سائقي التوصيل المستقلين**
- **شركات اللوجستيات الصغيرة**
- **مشغّلي النقل في المناطق الريفية**
- **التجار العابرين للحدود**

المشاركة بسلاسة في اقتصاد لوجستي عالمي مدعوم بتقنية بلوكشين Stellar.

## 🎯 السوق المستهدف

تشمل جمهورنا المستهدف الأساسي:
- شبكات اللوجستيات الأفريقية
- التجار من المؤسسات الصغيرة والمتوسطة
- بائعي التجارة الإلكترونية
- الشركات الناشئة في مجال البريد السريع
- اتحادات النقل
- مشغّلي التجارة العابرة للحدود

## 💰 نموذج الإيرادات

يحقق FaniLab الإيرادات من خلال المصادر التالية:
- رسوم خدمة الضمان المالي
- رسوم عمولة التوصيل
- رسوم التسوية العابرة للحدود
- تكاملات اللوجستيات للمؤسسات
- تحليلات لوجستية متميزة

## 🏗️ بنية العقد الذكي

تمثّل عقود FaniLab الذكية العمود الفقري لبروتوكول اللوجستيات اللاموثوق (trustless). وهي مسؤولة عن:
- حجز دفعة الضمان المالي
- الإفراج عن دفعة الضمان المالي
- التحقق من التسليم
- تسوية المعاملات
- التحقق من حالة التسليم
- بيانات وصفية لوجستية على السلسلة (on-chain)

### المتطلبات الوظيفية

تدعم بنية العقد ما يلي:
- **إنشاء الضمان المالي**: حجز الدفعة عند إنشاء التوصيل.
- **قبول السائق**: يقبل السائق مهمة التوصيل.
- **تأكيد التسليم**: يؤكد المستلم وصول الطرد.
- **الإفراج عن الضمان المالي**: يُفرَج عن الدفعة للسائق بعد التأكيد.
- **معالجة النزاعات**: يمكن تعليق الضمان المالي لحل النزاع.

### إصدار الأحداث
تُصدر العقود أحداثًا مهمة للفهرسة خارج السلسلة (off-chain):
- `delivery_created`
- `escrow_funded`
- `driver_assigned`
- `delivery_confirmed`
- `escrow_released`

## 🛠️ حزمة التقنيات

- **شبكة Stellar البلوكشينية**
- **عقود Soroban الذكية**
- **Rust**
- **Soroban SDK**
- **Stellar CLI**
- **Soroban CLI**
- **تجميع عقود WASM الذكية**

## ✨ ميزات المنصة

- إدارة ضمان مالي لامركزية
- تسوية فورية للسائقين
- حالات تسليم قابلة للتحقق
- بيانات وصفية لوجستية غير قابلة للتعديل
- حل نزاعات لا يتطلب ثقة مسبقة

## 🚀 مراحل التطوير

### المرحلة 1 — عقد الضمان المالي الذكي الأولي (MVP)
**التركيز:** عقد ذكي بسيط لدعم مدفوعات التوصيل القائمة على الضمان المالي.
- حجز دفعة الضمان المالي
- تسجيل معرّف التوصيل
- حالة تخزين الضمان المالي
- آلية الإفراج عن الدفعة

### المرحلة 2 — توسيع العقد الذكي اللوجستي
**التركيز:** تتبع متقدم وبيانات وصفية للشحنة.
- تتبع تعيين السائق
- تحديثات حالة التوصيل
- أحداث تأكيد التسليم
- تخزين البيانات الوصفية للشحنة

### المرحلة 3 — بروتوكول لوجستي بلوكشيني كامل
**التركيز:** الحوكمة اللامركزية والقدرات العابرة للحدود.
- آلية حل النزاعات
- تقييم سمعة السائقين
- التحقق اللامركزي من التسليم
- تسوية المدفوعات العابرة للحدود

## 📂 بنية المستودع

```text
fanilab-smartcontract/
├── contracts/
│   ├── escrow_contract/
│   │   ├── lib.rs
│   │   └── Cargo.toml
│   ├── delivery_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── dispute_resolution_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── fleet_management_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── identity_reputation_contract/
│   │   ├── lib.rs
│   │   ├── test.rs
│   │   └── Cargo.toml
│   ├── settlement_contract/
│   │   ├── src/
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   └── shared_types/
│       ├── lib.rs
│       └── Cargo.toml
├── docs/
│   ├── architecture/
│   │   ├── smart-contract-architecture.md
│   │   └── event-system.md
│   ├── contract-design/
│   │   └── escrow-design.md
│   ├── protocol/
│   │   └── delivery-protocol.md
│   ├── API.md
│   ├── DEPLOYMENT.md
│   ├── GOVERNANCE.md
│   ├── SECURITY_AUDIT.md
│   ├── TESTING.md
│   └── ARCHITECTURE_DECISION_RECORDS.md
├── scripts/
│   ├── deploy-all-contracts.sh
│   ├── initialize-all-contracts.sh
│   ├── deploy-contract.sh
│   └── initialize-contract.sh
├── sdk/
│   └── typescript/
├── .github/
│   ├── workflows/
│   │   ├── ci.yml
│   │   ├── release.yml
│   │   ├── security-audit.yml
│   │   └── deploy-testnet.yml
│   ├── ISSUE_TEMPLATE/
│   └── PULL_REQUEST_TEMPLATE.md
├── Cargo.toml
├── Cargo.lock
├── Makefile
├── .env.example
├── README.md
├── LICENSE
├── CONTRIBUTING.md
└── SECURITY.md
```

## ⚙️ تعليمات التثبيت

1. **تثبيت Rust والأدوات القياسية:**

   تُعلن مساحة العمل عن الحد الأدنى لإصدار Rust المدعوم (MSRV) عبر `rust-version` في `Cargo.toml`. استخدم سلسلة أدوات (toolchain) بهذا الإصدار أو أعلى (راجع `rust-toolchain.toml` / `Cargo.toml` للقيمة الدقيقة)؛ يفرض CI ذلك عبر وظيفة تحقق مخصصة لـ MSRV.

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   rustup target add wasm32v1-none
   ```

   > **ملاحظة:** `wasm32v1-none` مطلوب ليس فقط للبناء بل أيضًا لأمر الفحص اللغوي المحلي (`make lint`)، الذي يُشغّل نفس فحوصات clippy للمضيف ولـ WASM التي يستخدمها CI. ثبّته قبل تشغيل الفحص محليًا.

2. **تثبيت Stellar CLI:**
   ```bash
   cargo install --locked stellar-cli
   ```

3. **استنساخ المستودع:**
   ```bash
   git clone https://github.com/your-org/FaniLab-SmartContract.git
   cd FaniLab-SmartContract
   ```

4. **بناء العقود:**

   **لمستخدمي Linux / macOS (باستخدام Make):**

   لبناء جميع العقود:
   ```bash
   make build
   ```

   لبناء عقود محددة:
   ```bash
   make build-escrow
   make build-delivery
   make build-dispute
   ```

   لتشغيل الاختبارات:
   ```bash
   make test
   ```

   **لمستخدمي Windows (أو بدون Make):**

   يمكنك تشغيل أوامر `cargo` الأساسية مباشرة من المجلد الجذري:

   لبناء جميع العقود:
   ```bash
   cargo build --target wasm32v1-none --release
   ```

   لبناء عقود محددة:
   ```bash
   cargo build -p escrow_contract --target wasm32v1-none --release
   cargo build -p delivery_contract --target wasm32v1-none --release
   cargo build -p dispute_resolution_contract --target wasm32v1-none --release
   ```

   لتشغيل الاختبارات:
   ```bash
   cargo test
   ```

## 🚢 تعليمات نشر العقد

1. **إعداد هوية شبكة Stellar الخاصة بك:**
   ```bash
   stellar keys generate deployer
   ```

2. **تمويل الهوية على Testnet:**
   ```bash
   stellar keys fund deployer --network testnet
   ```

3. **نشر عقد الضمان المالي (Escrow):**
   ```bash
   ./scripts/deploy-contract.sh escrow_contract
   ```

4. **تهيئة العقد:**
   ```bash
   ./scripts/initialize-contract.sh escrow_contract
   ```

## 🔑 متغيرات البيئة

انسخ ملف `.env.example` إلى `.env` واملأ متغيراتك:

```env
STELLAR_NETWORK=testnet
SOROBAN_RPC_URL=https://soroban-testnet.stellar.org
CONTRACT_DEPLOYER_KEY=S...
NETWORK_PASSPHRASE="Test SDF Network ; September 2015"
```

## 🔄 خط أنابيب CI/CD

يستخدم هذا المشروع GitHub Actions لعمليات CI/CD. يُعد خط الأنابيب `.github/workflows/ci.yml` للقيام تلقائيًا بما يلي:
- تشغيل فحوصات تنسيق Rust (`cargo fmt`).
- تشغيل فحص Rust اللغوي (`cargo clippy`) لكل من المضيف وهدف `wasm32v1-none`، بما يتوافق مع أمر `make lint` المحلي.
- التحقق من الحد الأدنى لإصدار Rust المدعوم (MSRV) المُعلن في `Cargo.toml`.
- التحقق من سياسة النشر على Cargo (الحزم الداخلية فقط مُعلَّمة بـ `publish = false`).
- تجميع عقود Soroban.
- التحقق من بناء WASM.
- تنفيذ جميع اختبارات الوحدة والتكامل.

### سياسات البناء

- **الحد الأدنى لإصدار Rust المدعوم (MSRV):** مُعلَن باستمرار في مساحة العمل وبيانات الحزم الوصفية، ويفرضه عمل CI. يتطلب رفع MSRV مراجعة ومبررًا موثقًا في طلب السحب.
- **سياسة النشر:** حزم العقود و`shared_types` **داخلية فقط** ولا يتم نشرها في سجل (`publish = false`). تنشر الإصدارات ملفات ثنائية عبر `.github/workflows/release.yml`، وليس حزمًا (crates).
- **التدقيق الاستشاري:** تمتلك `.github/workflows/security-audit.yml` أداة `cargo-audit`، والتي تعمل وفق جدولها الزمني وعند طلبات السحب. لا يكرر `ci.yml` هذا التدقيق.

## 📊 حالة المشروع

![CI Status](https://github.com/fanilabs/fanilab-smartcontract/workflows/Rust%20CI/badge.svg)
![Security Audit](https://github.com/fanilabs/fanilab-smartcontract/workflows/Security%20Audit/badge.svg)
[![codecov](https://codecov.io/gh/fanilabs/fanilab-smartcontract/branch/main/graph/badge.svg)](https://codecov.io/gh/fanilabs/fanilab-smartcontract)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

- **الإصدار الحالي**: 0.2.0
- **حالة التدقيق**: قيد الانتظار
- **تغطية الاختبار**: > 80%
- **الشبكة**: Testnet (Mainnet قريبًا)

## 📚 التوثيق

- [مرجع API](../API.md)
- [دليل النشر](../DEPLOYMENT.md)
- [قائمة مراجعة التدقيق الأمني](../SECURITY_AUDIT.md)
- [دليل الاختبار](../TESTING.md)
- [نموذج الحوكمة](../GOVERNANCE.md)
- [سجلات قرارات البنية](../ARCHITECTURE_DECISION_RECORDS.md)

## 🤝 إرشادات المساهمة

يُرجى الاطلاع على ملف `CONTRIBUTING.md` لدينا للحصول على تفاصيل حول مدونة السلوك الخاصة بنا، وعملية تقديم طلبات السحب إلينا.

## 🔒 الأمان

الأمان هو أولويتنا القصوى. يُرجى الاطلاع على [SECURITY.md](../../SECURITY.md) للاطلاع على سياسة الأمان لدينا وعملية الإبلاغ عن الثغرات.

**مكافأة اكتشاف الثغرات**: نقدم مكافآت تصل إلى 50,000 دولار للاكتشافات الأمنية الحرجة.

## 📜 الترخيص

هذا المشروع مرخّص بموجب رخصة MIT - راجع ملف `LICENSE` للتفاصيل.

## 🌟 شكر وتقدير

- مؤسسة Stellar للتطوير (Stellar Development Foundation) على Soroban
- مجتمعَي Rust وStellar
- جميع المساهمين والداعمين لدينا

## 📞 التواصل والمجتمع

- **الموقع الإلكتروني**: https://fanilab.com
- **البريد الإلكتروني**: contact@fanilab.com
- **تويتر**: [@FaniLabHQ](https://twitter.com/FaniLabHQ)
- **ديسكورد**: [انضم إلى مجتمعنا](https://discord.gg/fanilab)
- **GitHub**: [منظمة FaniLab](https://github.com/fanilabs)

---

بُني بـ ❤️ بواسطة فريق FaniLab | مدعوم من Stellar Soroban
