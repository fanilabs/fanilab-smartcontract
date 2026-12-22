# تصميم عقد الضمان (Escrow)

## نظرة عامة

يُعدّ `escrow_contract` العمود الفقري المالي لمنصة FaniLab اللوجستية. فهو يدير قفل أصول Stellar (XLM وUSDC وغيرها) وإصدارها واستردادها لضمانات التوصيل. وكل توصيل على المنصة مدعوم بسجل ضمان يحتفظ بالأموال تحت الحفظ إلى أن يصل التوصيل إلى حالة نهائية.

**الحالة**: مُنفَّذ (المرحلة 1)

---

## دورة حياة الضمان وآلة الحالات

يتبع كل ضمان آلة حالات مُعرَّفة جيدًا، مُنفَّذة عبر `EscrowStatus`:

```
Locked ──► Released
  │
  ├──► Refunded
  │
  ├──► Holdback ──► Released   (release_holdback_escrow: المستلِم/المسؤول)
  │        │
  │        ├──► Released       (release_expired_holdback: بلا إذن، بعد انتهاء المهلة)
  │        │
  │        ├──► Paused (عبر raise_dispute  ← إصلاح #193)
  │        │
  │        └──► Paused (عبر freeze_funds من dispute_resolution_contract)
  │
  └──► Paused ──► Released
              ├──► Refunded
              └──► Split
```

> **المشكلة #193 (تم إصلاحها):** أصبحت الدالة `raise_dispute` تقبل الآن كلًّا من
> `Locked` و`Holdback` كحالتَي بداية. قبل هذا الإصلاح، لم تكن تُقبَل سوى `Locked`،
> مما جعل نافذة النزاع بعد التسليم بأكملها غير قابلة للوصول إطلاقًا: فبعد
> `confirm_delivery` يكون الضمان في حالة `Holdback`، ولذلك كانت أي محاولة لرفع
> نزاع تؤدي إلى `InvalidState`. أصبح الانتقال من `Holdback` إلى `Paused` عبر
> `raise_dispute` مسموحًا به الآن إلى جانب المسار القائم عبر `freeze_funds`
> (الذي يستدعيه `dispute_resolution_contract`).

| الحالة       | المعنى                                                          |
|-------------|------------------------------------------------------------------|
| `Locked`    | الأموال محتجزة في العقد. التوصيل معلّق/نشط/قيد النقل. |
| `Holdback`  | أكّد المستلِم استلام التوصيل. الأموال محتجزة في انتظار إصدارها للسائق. |
| `Released`  | تم صرف الأموال إلى السائق (أو خزينة الأسطول). حالة نهائية.   |
| `Refunded`  | أُعيدت الأموال إلى المُرسِل. حالة نهائية.                      |
| `Paused`    | الأموال مجمّدة بسبب نزاع نشط.                             |
| `Split`     | قُسِّمت الأموال بين المُرسِل والسائق بقرار من تسوية النزاع. حالة نهائية. |

لا تُدخَل حالة `Holdback` إلا عبر `mark_holdback_escrow`، التي لا يجوز استدعاؤها
إلا للمستلِم، والتي يستدعيها `delivery_contract::confirm_delivery` عند التأكيد.
والوصول إليها يعني أن السائق قد أدّى مهمته وقد نال رصيد سمعة عن التوصيل، ولذلك
تُخصَّص الأموال له.

#### انتهاء مهلة الحجز (المشكلة #192)

تُسجِّل الدالة `mark_holdback_escrow` قيمة `holdback_started_at` في `EscrowRecord`.
فإذا لم يستدعِ المستلِم أبدًا الدالة `release_holdback_escrow` ولم يجمّد أي
نزاع الضمان في حالة `Paused`، فستظل أموال السائق عالقة في `Holdback` إلى أجل
غير مسمى دون أي مخرج بلا إذن. وبمجرد انقضاء عدد الثواني المحدَّد في
`get_holdback_window()` منذ `holdback_started_at`، يجوز **لأي شخص** استدعاء
`release_expired_holdback(delivery_id)` لتسوية الضمان لصالح السائق (بعد خصم
رسوم المنصة)، باستخدام منطق التسوية نفسه المستخدَم في `release_holdback_escrow`.
واستدعاؤها قبل انقضاء المهلة يُرجِع `FaniLabError::TimelockNotElapsed`؛
واستدعاؤها على أي ضمان خلاف `Holdback` (بما في ذلك ضمان مُجمَّد/`Paused`) يُرجِع
`FaniLabError::InvalidState` — إذ لا يتأثر الضمان المُجمَّد بمهلة الحجز ويبقى
على مسار التحكيم الإداري.

تكون المهلة الافتراضية هي `DEFAULT_HOLDBACK_WINDOW_SECONDS` (3 أيام)، ويمكن
للمسؤول ضبطها عبر `set_holdback_window`، رهنًا بحد أدنى موثَّق هو
`MIN_HOLDBACK_WINDOW_SECONDS` (يوم واحد) — على غرار سابقة `dispute_time_limit`
في `dispute_resolution_contract`.

### قاعدة تفويض الاسترداد

تُحدَّد الحالات التي يُسمح فيها بالاسترداد، ومن يحق له تفعيله، بشكل غير متماثل
عن قصد:

| حالة الضمان | يجوز للمُرسِل الاسترداد | يجوز للمسؤول الاسترداد |
|--------------|-------------------|------------------|
| `Locked`     | نعم — إلغاء قبل التأكيد | نعم |
| `Holdback`   | **لا** | نعم (تحكيم) |
| `Paused`     | **لا** | نعم (تسوية نزاع) |
| `Released` / `Refunded` / `Split` | لا — حالة نهائية | لا — حالة نهائية |

يقتصر حق المُرسِل في الاسترداد المنفرد على حالة `Locked`. وبمجرد أن يتجاوز
الضمان هذه الحالة — سواء لأن المستلِم أكّد التسليم (`Holdback`) أو لأن نزاعًا
قد رُفع (`Paused`) — تصبح إعادة الأموال إلى المُرسِل نتيجة تحكيم، لا امتيازًا
للمُرسِل، وتتطلّب الدالة `refund_escrow` وجود المسؤول. وهذا يحمي مدفوعات
التوصيل المؤكَّد: فمن حالة `Holdback` لا يمكن للضمان أن يُسوَّى إلا لصالح
السائق عبر `release_holdback_escrow`، أو أن يُجمَّد للنزاع عبر `freeze_funds`،
أو أن يُحسَم بقرار من المسؤول.

### بنية سجل الضمان

```rust
pub struct EscrowRecord {
    pub sender: Address,
    pub recipient: Address,
    pub driver: Address,
    pub token: Address,         // عنوان عقد الأصل على Stellar
    pub amount: i128,
    pub status: EscrowState,
    pub created_at: u64,
    pub expires_at: Option<u64>,
    pub disputed_by: Option<Address>,
    pub disputed_at: Option<u64>,
  pub fleet_id: Option<u64>,
}
```

---

## الدوال الرئيسية

### `init(env, admin, token, platform_fee_bps)`
يُهيِّئ عقد الضمان بما يلي:
- عنوان مسؤول (حوكمة البروتوكول)
- عنوان عقد الأصل المدعوم
- معدّل رسوم المنصة بنقاط الأساس (مثال: 50 = 0.5٪)

يُرجِع `AlreadyInitialized` إذا استُدعيت أكثر من مرة.

### `set_dispute_resolution_contract(env, admin, dispute_contract)`
دالة مخصّصة للمسؤول فقط تهيّئ عنوان عقد تسوية النزاعات المستخدَم لتفويض
`freeze_funds`.

### `create_escrow(env, sender, recipient, driver, delivery_id, token, amount, fleet_id)`
يقفل المُرسِل الأموال في الضمان لتوصيل محدَّد. تقوم هذه الدالة بما يلي:
1. تحويل `amount` من الأصل المُهيَّأ من المُرسِل إلى العقد
2. إنشاء `EscrowRecord` بحالة `Locked`
3. تعيين `created_at` إلى الطابع الزمني الحالي للدفتر و`expires_at` إلى تاريخ الانتهاء الافتراضي
4. تخزين `fleet_id` الاختياري
5. إصدار حدث `escrow_funded`

يجب أن يفوِّض المُرسِل الاستدعاء. ويجب أن يطابق الأصل المُرسَل الأصل المُهيَّأ
للبروتوكول، وأن يكون المبلغ موجبًا.

### `release_escrow(env, caller, delivery_id)`
يُصدِر ضمانًا بحالة `Locked`. يجب أن يفوِّض المستلِم أو المسؤول الاستدعاء.

قبل الصرف، تقوم الدالة بما يلي:
1. التحقق مما إذا كان `fleet_management_contract` مُهيَّأً واستعلام عنوان صرف الأسطول (لإعادة توجيه الأموال إلى خزينة الأسطول بدلًا من السائق الفردي)
2. التحقق مما إذا كان `settlement_contract` مُهيَّأً واستعلام الأصل المفضَّل للسائق لمبادلات العملات عبر الحدود
3. اقتطاع رسوم المنصة وتحويلها إلى المسؤول
4. تحويل المبلغ الصافي إلى عنوان الصرف

يُصدِر حدث `escrow_released`.

### `refund_escrow(env, caller, delivery_id)`
يسترد الأموال المحتجزة إلى المُرسِل الأصلي. صالحة فقط من حالات `Locked`
أو `Holdback` أو `Paused`؛ وتُرفَض أي حالة أخرى بـ `InvalidState`.

يعتمد المستدعون المصرَّح لهم على الحالة، وفقًا لقاعدة تفويض الاسترداد أعلاه:
- من `Locked`: **المُرسِل** (وهذا هو المسار الذي تستخدمه `delivery_contract::cancel_delivery`) أو **المسؤول**
- من `Holdback` أو `Paused`: **المسؤول** فقط

يحوّل المبلغ الكامل مرة أخرى إلى المُرسِل ويضبط الحالة على `Refunded`.
يُصدِر حدث `escrow_refunded`.

### `reclaim_expired_escrow(env, delivery_id)`
تسمح لأي شخص باستعادة ضمان تجاوز طابعه الزمني `expires_at`. تُعاد الأموال إلى
المُرسِل. صالحة فقط من حالة `Locked`؛ ولا تتأثر بـ `Holdback`/انتهاء مهلة الحجز.
وهذا يمنع بقاء الأموال محتجزة إلى أجل غير مسمى.

### `release_expired_holdback(env, delivery_id)`
نظير بلا إذن لـ `release_holdback_escrow` (المشكلة #192). صالحة فقط من حالة
`Holdback`، وفقط بعد انقضاء عدد الثواني المحدَّد في `get_holdback_window()`
منذ `holdback_started_at`. تسوّي الضمان لصالح السائق، بعد خصم رسوم المنصة،
باستخدام منطق التسوية نفسه المستخدَم في `release_holdback_escrow`. تُرجِع
`FaniLabError::TimelockNotElapsed` إذا استُدعيت مبكرًا، أو `FaniLabError::InvalidState`
إذا لم يكن الضمان في حالة `Holdback` (مثلًا إذا جُمِّد إلى `Paused`). تمنع بقاء
أموال السائق محتجزة إلى أجل غير مسمى بسبب مستلِم غير فاعل.

### `set_holdback_window(env, admin, new_window_seconds)` / `get_holdback_window(env)`
مهلة حجز قابلة للضبط من قِبل المسؤول تستخدمها `release_expired_holdback`.
تكون افتراضيًا `DEFAULT_HOLDBACK_WINDOW_SECONDS` (3 أيام) ولا يمكن ضبطها دون
`MIN_HOLDBACK_WINDOW_SECONDS` (يوم واحد).

### `freeze_funds(env, caller, delivery_id)`
يُستدعى حصرًا من **عقد تسوية النزاعات** لتجميد ضمان عند رفع نزاع. ينقل الحالة
من `Locked` أو `Holdback` إلى `Paused`. وإذا كان الضمان مجمَّدًا بالفعل (`Paused`)
فإن الاستدعاء يكون عملية آمنة بلا أثر. يُصدِر حدث `funds_frozen`.

### `update_platform_fee(env, admin, new_fee_bps)`
دالة مخصّصة للمسؤول فقط لتحديث معدّل رسوم المنصة. يجب ألا تتجاوز الرسوم الجديدة
`MAX_PLATFORM_FEE_BPS` (1000 نقطة أساس = 10٪).

### `get_escrow(env, delivery_id)`
عرض للقراءة فقط يُرجِع `EscrowRecord` الكامل لمعرّف توصيل معيَّن. مفيد للمفهرِسات
خارج السلسلة ولعملية التحقق من الحالة المدمجة في عقد التوصيل.

### دوال الدُفعات والاستعلام

- `get_escrows_by_sender(env, sender)` — يُرجِع جميع معرّفات التوصيل لمُرسِل معيَّن
- `get_escrows_by_recipient(env, recipient)` — يُرجِع جميع معرّفات التوصيل لمستلِم معيَّن
- `get_escrows_by_driver(env, driver)` — يُرجِع جميع معرّفات التوصيل لسائق معيَّن

---

## نموذج الرسوم

عند كل إصدار ضمان، تُقتطع رسوم المنصة:

```rust
platform_fee = amount * platform_fee_bps / 10_000
```

- تُحوَّل الرسوم إلى عنوان المسؤول
- يُدفَع الباقي إلى السائق (أو خزينة الأسطول)
- تُحدَّد الرسوم عند التهيئة ويمكن للمسؤول تحديثها

### فئات الحجم

تتيح `set_volume_tiers(env, admin, tiers)` للمسؤول ضبط خصومات الرسوم القائمة
على الحجم. وتختار الدالة `get_effective_fee_bps` فئة بتصفح القائمة المخزَّنة
من النهاية إلى البداية، والعودة عند أول إدخال يستوفي حدّه `volume_threshold`
حجم المُرسِل، لذا يجب أن تكون القائمة مرتَّبة تصاعديًا حسب `volume_threshold`
كي يكون اختيار الفئة صحيحًا. ولضمان ذلك، تتحقق `set_volume_tiers` من قائمة
الفئات قبل كتابتها إلى التخزين وترفضها (بـ `EscrowError::InvalidFee`) إذا كانت:

- غير مرتَّبة تصاعديًا بصرامة حسب `volume_threshold` (وهذا يرفض أيضًا الحدود المكرَّرة)، أو
- تتجاوز قيمة `discount_bps` لأي فئة الحدَّ `MAX_PLATFORM_FEE_BPS` (1000 نقطة أساس = 10٪)

يُعدّ متجه الفئات الفارغ طريقة صريحة وصالحة لتعطيل نظام الفئات — فيرجع جميع
المُرسِلين إلى `platform_fee_bps` الأساسي.

---

## التفاعلات بين العقود

### تكامل إدارة الأسطول
عند تهيئة عقد إدارة الأسطول، يستعلم عقد الضمان عن `get_payout_address(driver, fleet_id)` لإعادة توجيه مدفوعات السائق إلى محفظة خزينة مالك الأسطول.

### تكامل عقد التسوية
عند تهيئة عقد التسوية، يستعلم عقد الضمان عن `get_driver_preference(driver)` قبل الصرف. وإذا كان السائق يفضّل أصلًا مختلفًا، يُجري عقد التسوية مبادلة عملة عبر صانع سوق آلي (AMM) على Soroban قبل التحويل النهائي.

### تكامل تسوية النزاعات
يُصرَّح لعقد تسوية النزاعات المُهيَّأ باستدعاء `freeze_funds`. وتُحسَم نتائج النزاعات من قِبل مسؤول الضمان عبر `resolve_dispute` أو `resolve_dispute_split`؛ ولا يملك العقد نقطة دخول باسم `unfreeze_funds`.

---

## الأحداث

| الموضوع (Topic)        | مُصدَر بواسطة             | الحمولة (Payload)                     |
|------------------------|--------------------------|--------------------------------------|
| `escrow_funded`        | `create_escrow`          | `EscrowFundedEvent { delivery_id, sender, token, amount }` |
| `escrow_released`      | `release_escrow`         | `EscrowReleasedEvent { delivery_id, driver, amount, platform_fee }` |
| `escrow_refunded`      | `refund_escrow`          | `EscrowRefundedEvent { delivery_id, sender, amount }` |
| `funds_frozen`         | `freeze_funds`           | `(caller, timestamp)`                |
| `platform_fee_updated` | `update_platform_fee`    | `(new_fee_bps)`                      |
| `holdback_expired_released` | `release_expired_holdback` | `(driver, amount, platform_fee)` |
| `holdback_window_updated`   | `set_holdback_window`      | `(admin, new_window_seconds)`    |

---

## اعتبارات الأمان

1. **التحكم في الوصول**: لا يمكن إصدار الضمانات أو استردادها إلا بواسطة العقود المصرَّح لها (التوصيل، النزاع). وتتطلّب دوال المسؤول مصادقة صريحة للمسؤول.
2. **الحماية من إعادة الدخول (Re-entrancy)**: تحدث جميع تغييرات الحالة قبل عمليات تحويل الرموز الخارجية.
3. **الانتهاء**: يمكن لأي شخص استعادة ضمانات `Locked` المنتهية عبر `reclaim_expired_escrow`، ويمكن لأي شخص إصدار ضمانات `Holdback` المنتهية إلى السائق عبر `release_expired_holdback`، مما يمنع احتجاز الأموال بشكل دائم في أي من الحالتين.
4. **آلية الإيقاف**: يمكن إيقاف البروتوكول مؤقتًا عبر المسؤول، مما يوقف جميع حركات الأموال للصيانة الطارئة.

---

## المستندات ذات الصلة

- [بنية العقود الذكية](../architecture/smart-contract-architecture.md)
- [بروتوكول التوصيل](../protocol/delivery-protocol.md)
- [نظام الأحداث](../../architecture/event-system.md)
