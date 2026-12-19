# بروتوكول التوصيل

## نظرة عامة

يدير `delivery_contract` دورة حياة طرد الشحن اللوجستي على منصة FaniLab. فهو يتتبّع حالة التوصيل، وتعيينات السائقين، والبيانات الوصفية طوال رحلة التوصيل — من الإنشاء وحتى إثبات التسليم.

يرتبط بروتوكول التوصيل ارتباطًا وثيقًا بـ**عقد الضمان** من أجل التسوية المالية، وبـ**عقد الهوية والسمعة** من أجل التحقق من السائق.

**الحالة**: مُنفَّذ (المرحلة 1)

---

## آلة حالات التوصيل

يتبع كل توصيل آلة حالات صارمة يفرضها `validate_transition()`. يسمح التنفيذ بالانتقال من `Delivered` إلى `Disputed` لنافذة النزاع التي تلي التأكيد، وتُحدَّد نافذة النزاع بـ `dispute_time_limit` في `dispute_resolution_contract`. وتُعدّ `Cancelled` و`Resolved` حالتين نهائيتين. وتُسجِّل `Resolved` أن نتيجة نزاع قد طُبِّقت على الضمان؛ وهي حالة متمايزة عن `Delivered` و`Cancelled`.

```
```mermaid
flowchart LR
    Pending --> Active --> InTransit --> Delivered
    Active --> Disputed
    InTransit --> Disputed
    Delivered --> Disputed
    Disputed --> Delivered
    Disputed --> Resolved
    Pending --> Cancelled
    Active --> Cancelled
    InTransit --> Cancelled
```

### الانتقالات المسموح بها

| من           | إلى          | المُحفِّز                                                          |
|--------------|-------------|------------------------------------------------------------------|
| `Pending`    | `Active`    | المُرسِل يموّل الضمان ← يصبح التوصيل نشطًا                       |
| `Pending`    | `Cancelled` | المُرسِل يُلغي قبل التمويل                                    |
| `Active`     | `InTransit` | السائق يستلم الطرد ويؤكّد ذلك                         |
| `Active`     | `Disputed`  | المُرسِل أو المستلِم أو السائق يرفع نزاعًا                    |
| `Active`     | `Cancelled` | المُرسِل يُلغي التوصيل                                       |
| `InTransit`  | `Delivered` | المستلِم يؤكّد التسليم (إثبات التسليم)                  |
| `InTransit`  | `Disputed`  | المُرسِل أو المستلِم أو السائق يرفع نزاعًا                    |
| `InTransit`  | `Cancelled` | المُرسِل يُلغي، أو يُستعاد ضمان منتهي الصلاحية                  |
| `Delivered`  | `Disputed`  | المُرسِل أو المستلِم أو السائق يرفع نزاعًا ضمن النافذة المحدَّدة |
| `Disputed`   | `Delivered` | مسموح به بواسطة `validate_transition()`؛ تُنهي نقاط الدخول الحالية لتسوية النزاعات النتائج بحالة `Resolved` |
| `Disputed`   | `Resolved`  | عقد تسوية النزاعات يطبّق استردادًا أو دفعًا أو تقسيمًا على الضمان |

تُعدّ `Cancelled` و`Resolved` حالتين نهائيتين. وتظل `Delivered` حالة صالحة قبل
النزاع، والانتقال من `Delivered` إلى `Disputed` مقيَّد بنافذة النزاع بدلًا من
كونه مخرجًا غير مشروط من حالة نهائية. ويتزامن التوصيل المحسوم مع ضمان بحالة
`Refunded` أو `Released` أو `Split`؛ ويُمثَّل التوصيل المحسوم لصالح السائق
بالحالة `Resolved` مع ضمان بحالة `Released`، لا بحالة `Delivered`.

### سجل التوصيل

```rust
pub struct DeliveryRecord {
    pub id: DeliveryId,          // معرّف من نوع u64
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>, // يُعيَّن بعد حالة Active
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub updated_at: u64,
}
```

---

## الدوال الرئيسية

### `init(env, admin, escrow_contract, identity_reputation_contract)`
يُهيِّئ عقد التوصيل بما يلي:
- عنوان المسؤول
- عنوان عقد الضمان (لتنسيق التمويل/الإصدار)
- عنوان عقد الهوية والسمعة (للتحقق من مستوى السائق)

يُرجِع `AlreadyInitialized` إذا استُدعيت أكثر من مرة.

### `create_delivery(env, sender, recipient, metadata)`
ينشئ توصيلًا جديدًا بحالة `Pending`. يقوم المُرسِل بما يلي:
1. تحديد عنوان المستلِم
2. تقديم البيانات الوصفية للتوصيل (المنشأ، الوجهة، وصف البضاعة، الوقت المقدَّر للتسليم)
3. الحصول على `DeliveryId` فريد (عدّاد تلقائي الزيادة)

يُصدِر حدث `delivery_created` مع معرّف التوصيل، والمُرسِل، والبيانات الوصفية.

### `assign_driver(env, caller, delivery_id, driver)`
يُعيِّن سائقًا لتوصيل. قواعد التحقق:
- لا يجوز إلا لـ**المُرسِل** أو **المسؤول** تعيين سائق
- يجب أن يكون التوصيل بحالة `Active`
- يجب أن يكون ملف تعريف السائق موجودًا في عقد الهوية والسمعة (عبر `get_driver_profile`)

ينقل الحالة إلى `Active` (إذا كانت `Pending`) ويخزِّن عنوان السائق.
يُصدِر حدث `driver_assigned`.

### `confirm_in_transit(env, driver, delivery_id)`
يؤكّد السائق المُعيَّن أنه استلم الطرد. التحقّقات:
- لا يجوز إلا للسائق المُعيَّن استدعاء هذا
- يجب أن يكون التوصيل بحالة `Active`

ينقل الحالة إلى `InTransit`.
يُصدِر حدث `delivery_in_transit`.

### `confirm_delivery(env, recipient, delivery_id)`
يؤكّد المستلِم اكتمال التسليم (إثبات التسليم). التحقّقات:
- لا يجوز إلا لمستلِم التوصيل استدعاء هذا
- يجب أن يكون التوصيل بحالة `InTransit`

لا يدفع هذا الاستدعاء للسائق فورًا. فهو ينقل التوصيل إلى حالة `Delivered`
ويستدعي الدالة `mark_holdback_escrow` في عقد الضمان، التي تنقل الضمان المطابق
إلى حالة `Holdback`. ولا يُدفَع للسائق إلا بعد استدعاء منفصل لـ
`release_holdback_escrow` من المستلِم أو المسؤول.

`Holdback` هي الحالة الوسيطة من جهة الضمان بين التأكيد والتسوية النهائية:
تُحجَز الأموال للسائق، لكنها لا تزال تتطلّب خطوة الإصدار اللاحقة قبل اكتمال الصرف.
يُصدِر حدث `delivery_confirmed`.

### `cancel_delivery(env, caller, delivery_id)`
يُلغي توصيلًا. يُصرَّح للمُرسِل عندما تسمح الحالة الحالية بالانتقال.

الانتقالات الصالحة: `Pending` ← `Cancelled`، و`Active` ← `Cancelled`،
و`InTransit` ← `Cancelled`. وتُحسَم التوصيلات المتنازَع عليها عبر تسوية
النزاعات وتنتقل إلى `Resolved`، لا إلى `Cancelled`.
يستدعي الدالة `refund_escrow` في عقد الضمان لإعادة الأموال إلى المُرسِل.
يُصدِر حدث `delivery_cancelled`.

### `dispute_delivery(env, reporter, delivery_id)`
يرفع نزاعًا على توصيل. الانتقالات الصالحة:
- `Active` ← `Disputed` (يجوز للمُرسِل أو المستلِم أو السائق الرفع)
- `InTransit` ← `Disputed` (يجوز للمُرسِل أو المستلِم أو السائق الرفع)

يُصرِّح عقد التوصيل للأطراف الثلاثة نفسها المُصرَّح لها في عقدَي الضمان وتسوية
النزاعات اليوم: المُرسِل، والمستلِم، والسائق. يعكس هذا المستند التنفيذ الفعلي
وليس افتراض تصميم أقدم؛ وإذا وسَّع عقد مستقبلي هذه المجموعة أو ضيّقها، فينبغي
تحديث هذا القسم ليطابق فرع التفويض الفعلي.

يستدعي الدالة `freeze_funds` في عقد الضمان لتجميد الضمان.
يُصدِر حدث `delivery_disputed`.

---

## تزامن الحالة المدمجة (ADR-010)

يوفّر عقد التوصيل عرضًا باسم `get_combined_state(delivery_id)` يجلب كلًّا من
سجل التوصيل وسجل الضمان المطابق، ثم يتحقق منهما مقابل الثوابت التالية:

| حالة التوصيل | حالة الضمان المتوقَّعة |
|-----------------|------------------------|
| `Pending`       | `Locked`               |
| `Active`        | `Locked`               |
| `InTransit`     | `Locked`               |
| `Delivered`     | `Holdback` أو `Released` |
| `Disputed`      | `Paused`               |
| `Resolved`      | `Refunded` أو `Released` أو `Split` |
| `Cancelled`     | `Refunded`             |

يُرجِع `(DeliveryRecord, EscrowRecord, is_synchronized)`. والقيمة المنطقية
`is_synchronized` تكون `false` إذا اكتُشف أي عدم تطابق، مما يتيح للمفهرِسات
والمدقِّقين خارج السلسلة اكتشاف اختلال التزامن.

---

## التفاعلات بين العقود

```
┌───────────────────┐     ┌─────────────────────┐
│  DeliveryContract  │────►│   EscrowContract    │
│                   │     │  fund_escrow         │
│  create_delivery  │     │  mark_holdback_escrow│
│  confirm_delivery │     │  release_holdback_escrow |
│  cancel_delivery  │     │  refund_escrow       │
│  dispute_delivery │     │  freeze_funds        │
│                   │     └─────────────────────┘
│  assign_driver    │────►│ IdentityReputation   │
│                   │     │  get_driver_profile  │
└───────────────────┘     └─────────────────────┘
```

---

## الأحداث

| الموضوع (Topic)        | مُصدَر بواسطة           | الحمولة (Payload)                                     |
|------------------------|------------------------|------------------------------------------------------|
| `delivery_created`     | `create_delivery`      | `(delivery_id, sender, metadata)`                    |
| `driver_assigned`      | `assign_driver`        | `(delivery_id, driver)`                              |
| `delivery_in_transit`  | `confirm_in_transit`   | `(delivery_id, driver, timestamp)`                   |
| `delivery_confirmed`   | `confirm_delivery`     | `(delivery_id, driver, timestamp)`                   |
| `delivery_cancelled`   | `cancel_delivery`      | `(delivery_id, caller)`                              |
| `delivery_disputed`    | `dispute_delivery`     | `(delivery_id, reporter, timestamp)`                 |

تستخدم جميع مواضيع الأحداث الدوال المساعدة المركزية في `shared_types::events`.
راجع مستند [نظام الأحداث](../../architecture/event-system.md) للتفاصيل.

---

## البيانات الوصفية للتوصيل

يتضمّن كل توصيل بيانات وصفية غنية:

```rust
pub struct DeliveryMetadata {
    pub delivery_id: u64,
    pub origin: String,              // بحد أقصى 256 حرفًا
    pub destination: String,         // بحد أقصى 256 حرفًا
    pub cargo_description: CargoDescriptor,
    pub created_at: u64,
    pub estimated_delivery: u64,
}

pub struct CargoDescriptor {
    pub weight_grams: u32,           // بحد أقصى 1,000,000 غرام (1,000 كغم)
    pub category: CargoCategory,     // Documents، Electronics، Perishables، Clothing، General
    pub fragile: bool,
}
```

---

## اعتبارات الأمان

1. **التحكم في الوصول**: تخضع تعيينات السائقين وانتقالات الحالة بدقة لقيود الأدوار (المُرسِل، السائق، المسؤول).
2. **التحقق من الحالة**: يُتحقَّق من كل انتقال مقابل آلة الحالات؛ وتُرجِع الانتقالات غير الصالحة `InvalidState`.
3. **الارتباط بالضمان**: تمر حركات الأموال دائمًا عبر عقد الضمان — ولا يحتفظ عقد التوصيل بالأموال مباشرةً أبدًا.
4. **التحقق من البيانات الوصفية**: يُتحقَّق من أطوال المنشأ/الوجهة ووزن البضاعة عند الإنشاء لمنع العبث أو تجاوز السعة.

---

## المستندات ذات الصلة

- [بنية العقود الذكية](../architecture/smart-contract-architecture.md)
- [تصميم عقد الضمان](../contract-design/escrow-design.md)
- [نظام الأحداث](../../architecture/event-system.md)
- [ADR-004: التحقق من انتقال الحالة](../../ARCHITECTURE_DECISION_RECORDS.md)
- [ADR-010: ارتباط آلة حالات التوصيل والضمان](../../ARCHITECTURE_DECISION_RECORDS.md)
