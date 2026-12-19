# مرجع واجهة برمجة عقود FaniLab الذكية

التوثيق الكامل للواجهة البرمجية لجميع عقود FaniLab الذكية.

## جدول المحتويات
- [الفهرسة والتعداد](#الفهرسة-والتعداد)
- [عقد الضمان](#عقد-الضمان)
- [عقد التوصيل](#عقد-التوصيل)
- [عقد حل النزاعات](#عقد-حل-النزاعات)
- [عقد إدارة الأسطول](#عقد-إدارة-الأسطول)
- [عقد سمعة الهوية](#عقد-سمعة-الهوية)
- [عقد التسوية](#عقد-التسوية)
- [الأنواع المشتركة](#الأنواع-المشتركة)

---

## الفهرسة والتعداد

يدعم البروتوكول فهارس ثانوية على السلسلة (on-chain) لتمكين استعلامات فعّالة
دون الحاجة إلى مفهرسات خارج السلسلة (off-chain indexers).

### الفهارس على السلسلة

تُحفَظ الفهارس الثانوية جنبًا إلى جنب مع السجلّات الأساسية في التخزين الدائم
(persistent storage) لِـ:
- **التوصيلات حسب المُرسِل** — جميع معرّفات التوصيل التي بدأها مُرسِل معيّن
- **التوصيلات حسب المستلِم** — جميع معرّفات التوصيل لمستلِم معيّن
- **التوصيلات حسب السائق** — جميع معرّفات التوصيل المُسندة إلى سائق معيّن
- **الضمانات حسب المُرسِل** — جميع معرّفات توصيل الضمان التي بدأها مُرسِل معيّن
- **الضمانات حسب المستلِم** — جميع معرّفات توصيل الضمان لمستلِم معيّن
- **الضمانات حسب السائق** — جميع معرّفات توصيل الضمان المُسندة إلى سائق معيّن
- **قوائم الأساطيل (Fleet Rosters)** — جميع السائقين (المعلَّقين والنشطين) في الأسطول

تُحفَظ هذه الفهارس تلقائيًا بواسطة العقود المعنية، وهي محدودة لمنع نمو
التخزين غير المحدود (حد أقصى 10,000 إدخال لكل فهرس).

#### دوال الاستعلام

**عقد التوصيل:**
- `get_deliveries_by_sender(sender: Address) -> Vec<DeliveryId>` — جميع التوصيلات حسب المُرسِل
- `get_deliveries_by_recipient(recipient: Address) -> Vec<DeliveryId>` — جميع التوصيلات إلى المستلِم
- `get_deliveries_by_driver(driver: Address) -> Vec<DeliveryId>` — جميع التوصيلات المُسندة إلى سائق
- `get_deliveries_page(owner: Address, kind: u32, offset: u32, limit: u32) -> Vec<DeliveryId>` — صفحة من فهرس التوصيل

**عقد الضمان:**
- `get_escrows_by_sender(sender: Address) -> Vec<u64>` — جميع معرّفات توصيل الضمان حسب المُرسِل
- `get_escrows_by_recipient(recipient: Address) -> Vec<u64>` — جميع معرّفات توصيل الضمان للمستلِم
- `get_escrows_by_driver(driver: Address) -> Vec<u64>` — جميع معرّفات توصيل الضمان للسائق
- `get_escrows_page(owner: Address, kind: u32, offset: u32, limit: u32) -> Vec<u64>` — صفحة من فهرس الضمان

**عقد إدارة الأسطول:**
- `get_fleet_roster(fleet_id: FleetId, offset: u32, limit: u32) -> Vec<Address>` — صفحة من السائقين النشطين في أسطول (الحد محدود بـ100)

### إرشادات التقسيم إلى صفحات (Pagination)

استخدم `get_deliveries_page` و `get_escrows_page` لاسترجاع فهارس أكبر من صفحة
واحدة. تقبل كلتا الدالتين `offset` يبدأ من صفر و `limit` محدودة بـ100؛ اطلب
الصفحات التالية بزيادة الإزاحة (offset) بعدد السجلّات المُرجَعة (مثلًا الإزاحات
0 و100 و200 بحدّ أقصى 100). يحدِّد `kind` الفهرس: `0` = المُرسِل، `1` =
المستلِم، `2` = السائق. يُرجِع المالك غير المعروف أو الإزاحة التي تتجاوز
النهاية متجهًا (vector) فارغًا. دوال الجلب غير المقسَّمة لصفحات للمُرسِل/
المستلِم/السائق مناسبة للفهارس الصغيرة لكنها تُرجِع 100 سجل كحد أقصى؛ استخدم
دوال الصفحات لتعداد الفهارس الأكبر.

### حل مؤقت: الفهرسة بإعادة تشغيل الأحداث

للتطبيقات خارج السلسلة التي تتطلب استعلامات متقدمة (مثل التوصيلات ضمن نطاق
تاريخ معيّن، أو حسب فئة البضاعة، أو نتائج مقسَّمة لصفحات)، النهج المؤقت
المُوصى به هو **الفهرسة بإعادة تشغيل الأحداث (event-replay indexing)**:

1. **جمع الأحداث** — إعادة تشغيل جميع أحداث العقد من دفتر الأستاذ التأسيسي (genesis ledger) أو لقطة معروفة
2. **بناء فهرس محلي** — الاحتفاظ بقاعدة بيانات قابلة للبحث (مثل PostgreSQL أو Elasticsearch) للأحداث المُحلَّلة
3. **الاشتراك في الأحداث الجديدة** — الاستماع إلى الأحداث الجديدة عبر Soroban RPC وإبقاء الفهرس المحلي محدَّثًا
4. **الاستعلام محليًا** — الإجابة عن الاستعلامات المعقَّدة مقابل الفهرس المحلي

**أنواع الأحداث الرئيسية للفهرسة:**
- `delivery_created(delivery_id, sender)` — تتبُّع طوابع زمنية للإنشاء، والمُرسِل، وتفاصيل البضاعة
- `escrow_funded(delivery_id)` — تتبُّع مبالغ الضمان والرموز
- `driver_assigned(delivery_id, driver)` — تتبُّع إسناد السائقين
- `delivery_confirmed(delivery_id, recipient)` — تتبُّع الإتمام
- `delivery_disputed(delivery_id, reporter)` — تتبُّع النزاعات
- `invite_accepted(fleet_id, driver)` — تتبُّع تغييرات عضوية الأسطول
- `driver_removed(fleet_id, driver)` — تتبُّع إزالة السائقين

**المزايا:**
- بيانات تاريخية كاملة وسجل تدقيق
- استعلامات متقدمة دون تعديل العقود
- تقسيم فعّال لصفحات وتصفية
- مرونة خارج السلسلة (الفهرس المحلي يستمر بشكل مستقل)

**العيوب:**
- يتطلب بنية تحتية خارجية
- احتمال تأخر في التزامن بين الحالة على السلسلة وخارجها
- تعقيد تشغيلي أعلى

---

## عقد الضمان

يدير الأمان المالي للتوصيلات من خلال الأموال المقفَلة.

### التهيئة

#### `init`
تهيئة عقد الضمان بإعدادات المسؤول والمنصة.

**المعاملات:**
- `admin: Address` - حساب المسؤول صاحب العمليات المميَّزة
- `token: Address` - عقد رمز Stellar المُهيَّأ؛ يجب أن يُنفِّذ واجهة `decimals()` الخاصة بالرمز
- `platform_fee_bps: u32` - رسم المنصة بنقاط الأساس (مثلًا 250 = 2.5%)

**التفويض:** ناشر العقد

**مثال:**
```rust
escrow_contract.init(
    &admin_address,
    &token_address,
    250 // 2.5% fee
);
```

### عمليات المسؤول

#### `update_platform_fee`
تحديث نسبة رسم المنصة.

**المعاملات:**
- `admin: Address` - عنوان المسؤول الحالي
- `new_fee_bps: u32` - الرسم الجديد بنقاط الأساس (الحد الأقصى 1000 = 10%)

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول
- `InvalidFee` - الرسم يتجاوز 10%

**مثال:**
```rust
escrow_contract.update_platform_fee(
    &admin_address,
    500 // 5% fee
);
```

#### `propose_admin`
بدء نقل المسؤول إلى عنوان جديد. يمكن للمسؤول الحالي إلغاء ترشيح معلَّق عبر
`cancel_admin_proposal` قبل أن يقبله المسؤول المُقترَح. يُصدِر هذا
`admin_proposed` مع `(current_admin, new_admin)`.

**المعاملات:**
- `current_admin: Address` - عنوان المسؤول الحالي
- `new_admin: Address` - المسؤول الجديد المُقترَح

**التفويض:** المسؤول الحالي

**مثال:**
```rust
escrow_contract.propose_admin(
    &current_admin,
    &new_admin_address
);
```

#### `cancel_admin_proposal`
إلغاء ترشيح المسؤول المعلَّق. يجوز الإلغاء فقط للمسؤول الحالي، ويجب أن يكون
هناك اقتراح معلَّق. يُصدِر `admin_proposal_cancelled` مع
`(current_admin, cancelled_admin)`.

**المعاملات:**
- `current_admin: Address` - عنوان المسؤول الحالي

**التفويض:** المسؤول الحالي

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول الحالي
- `InvalidState` - لا يوجد اقتراح مسؤول معلَّق

**مثال:**
```rust
escrow_contract.cancel_admin_proposal(&current_admin);
```

#### `accept_admin`
إتمام نقل المسؤول (يُستدعى من قِبل المسؤول المُقترَح).

**المعاملات:**
- `new_admin: Address` - المسؤول الجديد القابل للدور

**التفويض:** المسؤول المُقترَح

**مثال:**
```rust
escrow_contract.accept_admin(&new_admin_address);
```

#### `set_settlement_contract`
تهيئة عقد التسوية لمبادلات العملات.

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `settlement_contract: Address` - عنوان عقد التسوية

**التفويض:** المسؤول فقط

#### `confirm_settlement_contract`
تطبيق تغيير مُقترَح سابقًا على عقد التسوية بعد انقضاء مهلته الزمنية
(timelock). تقتصر `set_settlement_contract` على *اقتراح* التغيير فقط؛ وهذه
الدالة هي التي تُفعِّله. إذا لم تمضِ بعد نافذة
`SETTLEMENT_CONTRACT_TIMELOCK_SECONDS` (3 أيام)، يفشل الاستدعاء، بحيث لا
يستطيع مفتاح مسؤول مُخترَق إعادة توجيه المدفوعات بصمت دون نافذة التأخير.
راجع [`set_settlement_contract`](#set_settlement_contract) و
[`get_pending_settlement_contract`](#get_pending_settlement_contract) و
[`clear_settlement_contract`](#clear_settlement_contract) للثلاثية الكاملة
الخاصة بالمهلة الزمنية.

**المعاملات:**
- `admin: Address` - عنوان المسؤول

**التفويض:** المسؤول فقط

**الأخطاء:**
- `NoPendingSettlementChange` - لا يوجد اقتراح تغيير عقد تسوية في انتظار التأكيد
- `TimelockNotElapsed` - لم تنقضِ بعد المهلة الزمنية البالغة 3 أيام

**الأحداث:** `settlement_contract_updated`

**مثال:**
```rust
escrow_contract.confirm_settlement_contract(&admin_address);
```

#### `clear_settlement_contract`
إلغاء تهيئة عقد تسوية مُعَد سابقًا. بعد الإلغاء، تُرجِع
`get_settlement_contract` القيمة `None` وتتوقف المدفوعات عن التوجيه عبر
مبادلات التسوية. يزيل أيضًا أي تغيير معلَّق (مؤقَّت) لعقد التسوية. الإلغاء
عندما لا توجد تهيئة قائمة هو عملية لا تأثير لها (no-op) وتظل ناجحة.

**المعاملات:**
- `admin: Address` - عنوان المسؤول

**التفويض:** المسؤول فقط

**مثال:**
```rust
escrow_contract.clear_settlement_contract(&admin_address);
```

#### `set_fleet_management_contract`
تهيئة عقد إدارة الأسطول الذي يُستشار أثناء مدفوعات السائقين. عند التهيئة،
تستدعي `payout_driver` الدالة `get_payout_address(driver, fleet_id)` عليه
لأي ضمان يحمل `fleet_id` وتُرسِل أرباح السائق إلى العنوان الذي تُرجِعه.

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `fleet_contract: Address` - عنوان عقد إدارة الأسطول

**التفويض:** المسؤول فقط

**مثال:**
```rust
escrow_contract.set_fleet_management_contract(
    &admin_address,
    &fleet_contract_address
);
```

#### `clear_fleet_management_contract`
إلغاء تهيئة عقد إدارة أسطول مُعَد سابقًا (المشكلة #239)، على غرار
`clear_settlement_contract`. بعد الإلغاء، تُرجِع
`get_fleet_management_contract` القيمة `None` وتعود مدفوعات الضمانات
المرتبطة بأسطول إلى دفع السائق مباشرةً بدلًا من التوجيه عبر استدعاء
`get_payout_address` عبر العقود. الإلغاء عندما لا توجد تهيئة قائمة هو عملية
لا تأثير لها وتظل ناجحة.

**المعاملات:**
- `admin: Address` - عنوان المسؤول

**التفويض:** المسؤول فقط

**ملاحظة — لا وجود لـ`clear_dispute_resolution_contract`:** لا يملك
`set_dispute_resolution_contract` عمدًا نظيرًا للإلغاء. تُثبِّت `freeze_funds`
مستدعيها على عقد حل النزاعات المُهيَّأ وتقرأ ذلك العنوان متوقعةً وجوده، لذا
فإن إلغاء تهيئته سيُعطِّل بشكل دائم قدرة البروتوكول على تجميد ضمان مشبوه.
العلاج المقصود لعقد حل نزاعات يسيء التصرف هو إعادة توجيهه عبر
`set_dispute_resolution_contract`، لا إزالة التكامل.

#### `set_dispute_resolution_contract`
تهيئة عقد حل النزاعات الذي تستشيره `freeze_funds`. عند التهيئة، تُفوِّض
`freeze_funds` النزاع إليه عبر `get_driver_preference`؛ يُتوقَّع أن يبقى
العنوان موجودًا (راجع الملاحظة أعلاه — لا يوجد نظير لإلغاء التهيئة).

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `dispute_contract: Address` - عنوان عقد حل النزاعات

**التفويض:** المسؤول فقط

**مثال:**
```rust
escrow_contract.set_dispute_resolution_contract(
    &admin_address,
    &dispute_contract_address
);
```

#### `set_delivery_contract`
تهيئة عنوان عقد التوصيل الذي تستدعيه `create_escrow` و
`create_escrows_batch` عبر العقود للتحقق من سلامة التوصيل (المشكلة #295).
يقترح هذا الاستدعاء عنوانًا جديدًا؛ يبقى العنوان النشط دون تغيير حتى تنقضي
فترة المراجعة ذات الثلاثة أيام ويُستدعى `confirm_delivery_contract`.

عند التهيئة، تقوم نقطتا الإنشاء كلتاهما بما يلي:
1. التأكد من وجود سجل توصيل لمعرّف `delivery_id` المُرسَل (تُطلِق خطأً
   بـ `DeliveryNotFound` إذا لم يكن موجودًا، فتتراجع عن إنشاء الضمان وتمنع
   معرّفات توصيل يتيمة أو مستهلَكة بشكل دائم).
2. التحقق من أن `recipient` المُرسَل يطابق سجل التوصيل.
3. التحقق من أن `driver` المُرسَل يطابق سائق سجل التوصيل **إذا** أُسنِد سائق
   بالفعل (تم استدعاء `assign_driver`). إذا كان حقل السائق لا يزال `None`
   فيُؤجَّل التحقق — يمكن أن يسبق إنشاء الضمان إسناد السائق.

عندما **لا** تكون مُهيَّأة (أي أن `get_delivery_contract` تُرجِع `None`)،
تتصرف كلتا الدالتين تمامًا كما كانت قبل هذا التغيير، مما يجعل التحقق
اختياريًا بالكامل بالنسبة إلى عمليات النشر القائمة.

**ملاحظة تصميم:** يضيف التحقق استدعاءً واحدًا عبر العقود من نوع
`get_delivery` إلى المسار الحرج (hot path) لإنشاء الضمان. يُحكَم بأن فائدة
السلامة — منع الضمانات اليتيمة والضمانات ذات الأطراف غير المتطابقة التي
تستهلك `delivery_id` بشكل دائم عبر حارس `DuplicateDelivery` — تفوق التكلفة
في الموارد بالنسبة إلى عمليات النشر التي تُفعِّلها. يمكن لعمليات النشر التي
لا تتحمل هذا العبء إبقاء عقد التوصيل غير مُهيَّأ.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يطابق المسؤول المحفوظ)
- `delivery_contract: Address` - عنوان عقد `delivery_contract` المنشور

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول المُهيَّأ
- `NotInitialized` - العقد لم يُهيَّأ

**الأحداث:** `delivery_contract_change_proposed`؛ يُصدِر التأكيد
`delivery_contract_updated`.

#### `confirm_delivery_contract`
تطبيق عقد التوصيل المعلَّق بعد فترة مراجعته ذات الثلاثة أيام.

**المعاملات:** لا شيء

**التفويض:** بلا إذن (permissionless) بعد وقت تفعيل الاقتراح

**مثال:**
```rust
escrow_contract.set_delivery_contract(
    &admin_address,
    &delivery_contract_address,
);
```

#### `get_delivery_contract`
إرجاع عنوان عقد التوصيل المُهيَّأ، أو `None` إذا كان التحقق من التوصيل
معطَّلًا.

**المعاملات:** لا شيء

**القيمة المُرجَعة:** `Option<Address>`

**مثال:**
```rust
let addr: Option<Address> = escrow_contract.get_delivery_contract();
```

#### `update_slippage_tolerance`
تحديث هامش التسامح مع الانزلاق السعري (slippage tolerance، بنقاط الأساس)
المُستخدَم عند تنفيذ مبادلات التسوية. القيمة الافتراضية هي 500 (5%)؛ الحد
الأقصى هو 10000 (100%).

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `new_slippage_bps: u32` - هامش التسامح الجديد بنقاط الأساس (الحد الأقصى 10000)

**التفويض:** المسؤول فقط

**الأحداث:** `slippage_tolerance_updated` مع القيم السابقة والجديدة بنقاط الأساس

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول
- `InvalidFee` - هامش التسامح مع الانزلاق يتجاوز 10000

**مثال:**
```rust
escrow_contract.update_slippage_tolerance(
    &admin_address,
    300 // 3% slippage tolerance
);
```

#### `set_volume_tiers`
استبدال جدول شرائح خصم الحجم المُستخدَم لحساب خصومات رسوم المُرسِل. تُطابِق
كل شريحة حدّ حجم للمُرسِل (راجع `get_sender_volume`) بخصم (بنقاط الأساس)
يُطرَح من رسم المنصة الأساسي. يجب أن تكون الشرائح تصاعدية بدقة حسب
`volume_threshold` (دون تكرار، ودون تسلسلات تنازلية)، ويجب ألا يتجاوز كل
`discount_bps` الحد الأقصى لرسم المنصة (1000 = 10%).

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `tiers: Vec<VolumeTier>` - قائمة مرتَّبة من `VolumeTier { volume_threshold: u32, discount_bps: u32 }`

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول
- `InvalidFee` - شريحة ما لديها `discount_bps > 1000`، أو الحدود ليست تصاعدية بدقة (تكرار أو تنازل)

**الأحداث:** `volume_tiers_updated`

**مثال:**
```rust
let mut tiers = Vec::new(&env);
tiers.push_back(&VolumeTier { volume_threshold: 0,      discount_bps: 0   });
tiers.push_back(&VolumeTier { volume_threshold: 1_000,  discount_bps: 100 });
tiers.push_back(&VolumeTier { volume_threshold: 10_000, discount_bps: 250 });
escrow_contract.set_volume_tiers(&admin_address, &tiers);
```

#### `set_paused`
قاطع دارة طوارئ (emergency circuit breaker). عند الإيقاف المؤقت، تُحظَر كل
عملية تُنشئ ضمانًا جديدًا أو تُحرِّك أموالًا خارج العقد.

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `paused: bool` - حالة الإيقاف الجديدة

**التفويض:** المسؤول فقط

**محظور أثناء الإيقاف:** `create_escrow` و `create_escrows_batch` و
`mark_holdback_escrow` و `release_escrow` و `refund_escrow` و
`resolve_dispute` و `resolve_dispute_split` و `release_holdback_escrow` و
`reclaim_expired_escrow` — تُطلِق كل منها خطأً بـ `ProtocolPaused` (رمز
الخطأ 11).

**يبقى متاحًا أثناء الإيقاف:** `freeze_funds` و `raise_dispute` (لا تحرِّك
أيٌّ منهما أموالًا — تنقلان فقط ضمانًا إلى حالة النزاع `Paused`، بحيث يمكن
للمسؤولين/عقد النزاع إبقاء الإشارة إلى ضمان مشبوه ممكنةً أثناء الحادثة)
و `sweep_untracked_balance` (المقيَّدة أصلًا بالمسؤول فقط، وتُستخدَم لاسترداد
أرصدة رموز ضالة).

**مثال:**
```rust
escrow_contract.set_paused(&admin_address, true);  // halt fund movement
escrow_contract.set_paused(&admin_address, false); // resume
```

#### `is_paused`
إرجاع حالة الإيقاف الحالية للبروتوكول.

**المعاملات:** لا شيء

**القيمة المُرجَعة:** `bool`

### دورة حياة الضمان

#### `create_escrow`
قفل الأموال لأجل توصيل.

**المعاملات:**
- `sender: Address` - المُرسِل المموِّل للضمان
- `recipient: Address` - مستلِم التوصيل
- `driver: Address` - السائق المُسنَد
- `delivery_id: u64` - معرّف التوصيل الفريد
- `token: Address` - الرمز المراد قفله
- `amount: i128` - المبلغ المراد قفله

**التفويض:** المُرسِل

**الأخطاء:**
- `DuplicateDelivery` - يوجد ضمان بالفعل لمعرّف التوصيل هذا
- `InsufficientFunds` - رصيد المُرسِل منخفض جدًا

**الأحداث:** `escrow_funded`

**مثال:**
```rust
escrow_contract.create_escrow(
    &sender,
    &recipient,
    &driver,
    1u64,              // delivery_id
    &usdc_token,       // token address
    50_000_000i128     // 50 USDC (6 decimals)
);
```

#### `release_escrow`
الإفراج عن الأموال للسائق بعد نجاح التوصيل.

**المعاملات:**
- `caller: Address` - المستلِم أو المسؤول
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** المستلِم أو المسؤول

**الأخطاء:**
- `Unauthorized` - المستدعي غير مخوَّل
- `InvalidState` - الضمان ليس في حالة Locked
- `DeliveryNotFound` - لا يوجد ضمان لهذا التوصيل
- `InsufficientFunds` - رصيد العقد غير كافٍ

**الأحداث:** `escrow_released`

**تغييرات الحالة:**
- تحويل (amount - platform_fee) إلى السائق
- تحويل platform_fee إلى المسؤول
- ضبط حالة الضمان إلى Released

**مثال:**
```rust
escrow_contract.release_escrow(
    &recipient,
    1u64  // delivery_id
);
```

#### `refund_escrow`
استرداد الأموال للمُرسِل لضمان لا يزال قابلًا للاسترداد.

**المعاملات:**
- `caller: Address` - المُرسِل أو المسؤول
- `delivery_id: u64` - معرّف التوصيل

**التفويض:**
- من `Locked`: المُرسِل أو المسؤول
- من `Holdback` أو `Paused`: المسؤول فقط
- من `Released` أو `Refunded` أو `Split`: مرفوض بـ `InvalidState`

**الأخطاء:**
- `Unauthorized` - المستدعي غير مخوَّل لهذه الحالة
- `InvalidState` - الضمان ليس في `Locked` أو `Paused` أو `Holdback`
- `DeliveryNotFound` - لا يوجد ضمان لهذا التوصيل
- `InsufficientFunds` - رصيد العقد غير كافٍ

**الأحداث:** `escrow_refunded`

**السمعة:** لا شيء. تحدث تعديلات السمعة حصريًا في
`dispute_resolution_contract`، وهو العقد المُدرَج في قائمة السماح
(allowlist) الخاصة بـ `AuthorizedContract` في `identity_reputation_contract`.
كانت هذه الدالة تستدعي سابقًا `decrease_reputation` مباشرةً عند الاسترداد من
`Holdback`، مما كان يتراجع بخطأ `Unauthorized` لأن عقد الضمان ليس في تلك
القائمة — فكان كل استرداد من Holdback مستحيلًا وتظل أموال الضمان مقفَلة بشكل
دائم (المشكلة #468). الاسترداد الذي يعكس ضمان Holdback تم تحكيمه عبر نزاع
يمر عبر `resolve_dispute_refund_sender`، التي تُطبِّق العقوبة بنفسها.

**مثال:**
```rust
// Locked escrow: sender may self-refund.
escrow_contract.refund_escrow(
    &sender,
    1u64  // delivery_id
);

// Disputed / holdback escrow: admin-only refund.
escrow_contract.refund_escrow(
    &admin,
    2u64  // delivery_id
);
```

#### `raise_dispute`
إيقاف الضمان مؤقتًا كجزء من نزاع مُسجَّل. **ليست نقطة دخول للمستخدم** — تُستدعى
من قِبل `delivery_contract::raise_dispute` بينما يُسجِّل
`dispute_resolution_contract::raise_dispute` حالة `DisputeCase`، ويمكن أيضًا
تشغيلها مباشرةً من قِبل عقد النزاع.

**المعاملات:**
- `caller: Address` - يجب أن يكون `dispute_resolution_contract` المُهيَّأ
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** عقد `dispute_resolution_contract` المُهيَّأ فقط، المضبوط عبر
`set_dispute_resolution_contract` (المشكلة #445). كان بإمكان المُرسِل أو
المستلِم أو السائق سابقًا إيقاف الضمان مباشرةً، مما كان يُيتِّم الأموال دون
حالة نزاع قابلة للحل.

**الأخطاء:**
- `NotInitialized` - لا يوجد عقد نزاع مُهيَّأ
- `Unauthorized` - المستدعي ليس عقد النزاع المُهيَّأ
- `InvalidState` - الضمان ليس في حالة Locked أو Holdback

**الأحداث:** `delivery_disputed`

**تغييرات الحالة:**
- ضبط حالة الضمان إلى Paused
- تسجيل مُبادِر النزاع والطابع الزمني

#### `freeze_funds`
نقل ضمان في حالة `Locked` أو `Holdback` إلى حالة النزاع `Paused` دون تحريك
أي أموال. هذا هو النظير على جانب الضمان لدالة `raise_dispute`، مُقيَّد بعقد
حل النزاعات المُهيَّأ بحيث تستطيع آلية النزاع فقط تشغيله.

**المعاملات:**
- `caller: Address` - يجب أن يساوي عقد حل النزاعات المُهيَّأ
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** عقد حل النزاعات المُهيَّأ فقط

**القيمة المُرجَعة:** لا شيء

**الأخطاء:**
- `Unauthorized` - `caller` ليس عقد حل النزاعات المُهيَّأ
- `NotInitialized` - لم يُهيَّأ أي عقد حل نزاعات
- `InvalidState` - الضمان في حالة `Released` أو `Refunded` أو `Split`؛ الأموال
  غادرت بالفعل، لذا فإن تجميدها سيترك عقد النزاع مع `DisputeCase` غير قابلة
  للحل
- `DeliveryNotFound` - لا يوجد ضمان لـ `delivery_id`

**الأحداث:** `funds_frozen` — `(caller, timestamp)`

**ملاحظات:**
- تجميد ضمان في حالة `Paused` بالفعل هو عملية موثَّقة وآمنة لا تأثير لها.
  يمكن لمسار النزاع الوصول شرعيًا إلى `Paused` مرتين (`Delivered → Disputed`
  بعد أن يكون `raise_dispute` مباشر قد جمَّد الضمان بالفعل)، ويجب ألا يتسبب
  التجميد الثاني في تراجع معاملة النزاع المحيطة.
- غير مرتبط عمدًا بإيقاف البروتوكول: لا يُحرِّك أي أموال أبدًا، لذا يمكن
  تجميد ضمان مشبوه بينما البروتوكول متوقف لأجل حادثة غير متعلقة.
- يعود الضمان المُجمَّد إلى التحكيم عبر المسؤول — وهو مستثنى من
  `release_expired_holdback`، التي تقبل فقط `Holdback`.

#### `resolve_dispute`
قرار المسؤول: الإفراج للسائق أو الاسترداد للمُرسِل.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `delivery_id: u64` - معرّف التوصيل
- `release_to_driver: bool` - true = إفراج، false = استرداد

**التفويض:** المسؤول فقط

بالنسبة إلى الضمانات التي تبلغ 1,000,000 وحدة رمز خام فأكثر، تُرفَض استدعاءات
المسؤول المباشرة؛ يجب أن تمر الأحكام عالية القيمة عبر
`dispute_resolution_contract` وتحظى بموافقة وسيطَين (mediators) مختلفَين.

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول
- `InvalidState` - الضمان ليس في حالة Paused

**الأحداث:** `dispute_resolved`، و`escrow_released` أو `escrow_refunded`

**مثال:**
```rust
escrow_contract.resolve_dispute(
    &admin,
    1u64,   // delivery_id
    true    // true = release to driver
);
```

#### `resolve_dispute_split`
قرار المسؤول: تقسيم الأموال بين المُرسِل والسائق.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `delivery_id: u64` - معرّف التوصيل
- `sender_share_bps: u32` - حصة المُرسِل بنقاط الأساس (0-10000)

**التفويض:** المسؤول فقط

بالنسبة إلى الضمانات التي تبلغ 1,000,000 وحدة رمز خام فأكثر، تُرفَض استدعاءات
المسؤول المباشرة؛ يجب أن تمر الأحكام عالية القيمة عبر
`dispute_resolution_contract` وتحظى بموافقة وسيطَين مختلفَين.

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول
- `InvalidState` - الضمان ليس في حالة Paused
- `InvalidFee` - sender_share_bps > 10000

**الأحداث:** `dispute_resolved`

**مثال:**
```rust
escrow_contract.resolve_dispute_split(
    &admin,
    1u64,    // delivery_id
    6000     // 60% to sender, 40% to driver
);
```

#### `mark_holdback_escrow`
نقل ضمان في حالة `Locked` إلى `Holdback` بعد أن يؤكّد المستلِم التوصيل.

تُستدعى هذه الدالة تلقائيًا من قِبل `delivery_contract::confirm_delivery` —
لا يُطلَق سراح الضمان فورًا؛ بل يدخل نافذة احتجاز قصيرة (holdback window)
حتى يتمكن المستلِم من رفع نزاع قبل أن يجمع السائق الأموال.

**المعاملات:**
- `caller: Address` - المستلِم (يجب أن يوقِّع)
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** المستلِم فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المستلِم
- `InvalidState` - الضمان ليس في حالة `Locked`

**الأحداث:** `escrow_holdback_marked`

**تغييرات الحالة:**
- ضبط حالة الضمان إلى `Holdback`
- تسجيل الطابع الزمني `holdback_started_at` (تستخدمه `release_expired_holdback`)

**مثال:**
```rust
escrow_contract.mark_holdback_escrow(&recipient, &delivery_id);
```

#### `release_holdback_escrow`
الإفراج عن ضمان في حالة `Holdback` للسائق. يُستدعى من قِبل المستلِم عند
رضاه، أو من قِبل المسؤول كمسار استرداد.

**المعاملات:**
- `caller: Address` - المستلِم أو المسؤول
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** المستلِم أو المسؤول

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المستلِم ولا المسؤول
- `InvalidState` - الضمان ليس في حالة `Holdback`
- `InsufficientFunds` - رصيد العقد غير كافٍ

**الأحداث:** `escrow_released`

**تغييرات الحالة:**
- تحويل `(amount − platform_fee)` إلى السائق (أو خزينة الأسطول إذا كان مرتبطًا بأسطول)
- تحويل `platform_fee` إلى المسؤول
- ضبط حالة الضمان إلى `Released`

**مثال:**
```rust
escrow_contract.release_holdback_escrow(&recipient, &delivery_id);
```

#### `release_expired_holdback`
النظير بلا إذن (permissionless) لدالة `release_holdback_escrow`. بمجرد أن
يبقى ضمان في حالة `Holdback` لمدة `get_holdback_window()` ثانية على الأقل
منذ أن ضبط `mark_holdback_escrow` قيمة `holdback_started_at`، **يستطيع أي
شخص** استدعاء هذه الدالة لتسويته للسائق.

بدون صمام الأمان هذا، يمكن لمستلِم غير مستجيب لا يستدعي
`release_holdback_escrow` أبدًا (ولا يرفع نزاعًا) أن يُعلِّق أموال السائق في
`Holdback` إلى أجل غير مسمى، لأن المخارج الأخرى الوحيدة تتطلب إجراءً من
المستلِم أو المسؤول. (المشكلة #192)

ضمان في حالة `Paused` (مُجمَّد عبر `freeze_funds` / `raise_dispute`) غير
متأثِّر — تقبل هذه الدالة فقط `Holdback`؛ يبقى الضمان المُجمَّد تحت تحكيم
المسؤول.

**المعاملات:**
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** بلا إذن (أي مستدعٍ)

**الأخطاء:**
- `InvalidState` - الضمان ليس في `Holdback`، أو `holdback_started_at` مفقود
- `TimelockNotElapsed` - لم تنقضِ بعد نافذة الاحتجاز
- `InsufficientFunds` - رصيد العقد غير كافٍ

**الأحداث:** `holdback_expired_released`

**تغييرات الحالة:**
- نفس `release_holdback_escrow`: تحويل الأموال إلى السائق، والرسم إلى
  المسؤول، وضبط الحالة إلى `Released`

**مثال:**
```rust
// After the holdback window has passed, anyone may call:
escrow_contract.release_expired_holdback(&delivery_id);
```

#### `set_holdback_window`
إعداد مخصَّص للمسؤول فقط: ضبط نافذة الاحتجاز (بالثواني) التي يجب أن تنقضي
قبل إمكان استدعاء `release_expired_holdback`.

يجب أن تكون النافذة بين `MIN_HOLDBACK_WINDOW_SECONDS` (86,400 ثانية = يوم
واحد) و `MAX_HOLDBACK_WINDOW_SECONDS` (31,536,000 ثانية = سنة واحدة) بما في
ذلك الحدّين. يضمن الحد الأدنى أن يملك المستلِم فرصة واقعية إما للإفراج عن
الضمان أو رفع نزاع قبل أن يطالب السائق به من جانب واحد؛ ويمنع الحد الأقصى
جداول زمنية إفراج غير عملية. القيمة الافتراضية عند عدم ضبط أي قيمة هي
`DEFAULT_HOLDBACK_WINDOW_SECONDS` (259,200 ثانية = 3 أيام).

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `new_window_seconds: u64` - نافذة الاحتجاز الجديدة بالثواني (يجب أن تكون بين 86,400 و31,536,000 شاملةً)

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ
- `InvalidState` - `new_window_seconds` خارج النطاق المسموح به من 86,400 إلى 31,536,000 ثانية

**الأحداث:** `holdback_window_updated`

**تغييرات الحالة:**
- تخزين نافذة الاحتجاز الجديدة في تخزين المثيل (instance storage)
- تمديد مدة بقاء (TTL) المثيل

**مثال:**
```rust
// Set a 5-day holdback window:
escrow_contract.set_holdback_window(
    &admin_address,
    5 * 24 * 60 * 60  // 432_000 seconds
);
```

#### `get_holdback_window`
إرجاع نافذة الاحتجاز المُهيَّأة حاليًا بالثواني، مع الرجوع إلى
`DEFAULT_HOLDBACK_WINDOW_SECONDS` (259,200 ثانية = 3 أيام) إذا لم تُضبَط أي
قيمة عبر `set_holdback_window`.

**المعاملات:** لا شيء

**القيمة المُرجَعة:** `u64` — نافذة الاحتجاز بالثواني

**مثال:**
```rust
let window: u64 = escrow_contract.get_holdback_window();
```

#### `reclaim_expired_escrow`
استرداد بلا إذن لضمان انقضت مهلته، يُعيد الأموال إلى المُرسِل الأصلي. هذا هو
صمام الأمان لضمان في حالة `Locked` لم يُتمِّم سائقه التوصيل ولم يرفع مستلِمه
أي نزاع.

**المعاملات:**
- `delivery_id: u64` - معرّف التوصيل

**التفويض:** غير مطلوبة — يمكن لأي شخص استدعاء هذه الدالة

**القيمة المُرجَعة:** لا شيء

**الأخطاء:**
- `ProtocolPaused` - البروتوكول متوقف مؤقتًا
- `DeliveryNotFound` - لا يوجد ضمان لـ `delivery_id`
- `InvalidState` - الضمان ليس في حالة `Locked`، أو لم تنقضِ المهلة بعد، أو لا
  يملك الضمان قيمة `expires_at`
- `InsufficientFunds` - رصيد رمز العقد لا يغطي الاسترداد، أو إجمالي المبلغ
  المقفَل المُسجَّل يتجاوز رصيد العقد

**الأحداث:** `escrow_refunded`

**تغييرات الحالة:**
- ضبط حالة الضمان إلى `Refunded`
- تقليل إجمالي المبلغ المقفَل للرمز
- تحويل كامل المبلغ المضمون مرة أخرى إلى المُرسِل

**ملاحظات:**
- يمكن استرداد الضمانات في حالة `Locked` فقط. يخرج ضمان `Holdback` عبر
  [`release_holdback_escrow`](#release_holdback_escrow) أو
  [`release_expired_holdback`](#release_expired_holdback)؛ تنتظر الضمانات
  `Paused` تحكيم نزاع من المسؤول.
- لاسترداد ضمان وإلغاء التوصيل المطابق في استدعاء واحد، استخدم
  `delivery_contract::reclaim_delivery_expired_escrow` بدلًا من ذلك.

**مثال:**
```rust
// Anyone can reclaim once the escrow has expired.
escrow_contract.reclaim_expired_escrow(&delivery_id);
```

### دوال الاستعلام

#### `get_admin`
إرجاع عنوان المسؤول الحالي.

**القيمة المُرجَعة:** `Address`

#### `get_token`
إرجاع عنوان الرمز المُهيَّأ.

**القيمة المُرجَعة:** `Address`

#### `get_platform_fee`
إرجاع رسم المنصة الحالي بنقاط الأساس.

**القيمة المُرجَعة:** `u32`

#### `get_protocol_version`
إرجاع رقم إصدار البروتوكول.

**القيمة المُرجَعة:** `u32`

#### `get_settlement_contract`
إرجاع عنوان عقد التسوية إذا كان مُهيَّأ.

**القيمة المُرجَعة:** `Option<Address>`

#### `get_pending_settlement_contract`
إرجاع تغيير عقد التسوية المعلَّق (المؤقَّت)، إن وُجد، بحيث يمكن للعملاء خارج
السلسلة عرض تغيير توجيه المدفوعات القادم أثناء نافذة المهلة الزمنية البالغة
3 أيام. راجع [`set_settlement_contract`](#set_settlement_contract) و
[`confirm_settlement_contract`](#confirm_settlement_contract) و
[`clear_settlement_contract`](#clear_settlement_contract) للثلاثية الكاملة
الخاصة بالمهلة الزمنية. تُرجِع `None` عند عدم وجود تغيير معلَّق.

**القيمة المُرجَعة:** `Option<PendingSettlementContract>` — `{ settlement_contract: Address, activates_at: u64 }`

#### `get_fleet_management_contract`
إرجاع عنوان عقد إدارة الأسطول المُهيَّأ، أو `None` إذا لم يُضبَط أي عنوان أو
تم إلغاؤه عبر `clear_fleet_management_contract`.

**القيمة المُرجَعة:** `Option<Address>`

#### `get_dispute_resolution_contract`
إرجاع عنوان عقد حل النزاعات المُهيَّأ، أو `None` إذا لم يُضبَط أي عنوان.

**القيمة المُرجَعة:** `Option<Address>`

#### `get_identity_contract`
إرجاع عنوان عقد الهوية/السمعة المُهيَّأ، أو `None` إذا لم يُضبَط أي عنوان.
يستخدمه عقد الضمان لحل هوية أطراف الضمان أثناء تدفقات النزاع والتسوية.

**المعاملات:** لا شيء

**القيمة المُرجَعة:** `Option<Address>`

#### `get_slippage_tolerance`
إرجاع هامش التسامح مع الانزلاق السعري الحالي بنقاط الأساس (الافتراضي 500 = 5%)
المُستخدَم عند تنفيذ مبادلات التسوية.

**القيمة المُرجَعة:** `u32`

#### `get_total_locked`
إرجاع إجمالي مبلغ `token` المقفَل حاليًا عبر جميع الضمانات. هذا هو المقياس
الرئيسي الذي يشير إليه `docs/MONITORING.md` وأساس
`get_untracked_balance` / `sweep_untracked_balance`.

**المعاملات:**
- `token: Address` - الرمز المراد الاستعلام عنه

**القيمة المُرجَعة:** `i128`

#### `get_sender_volume`
إرجاع عدد مدفوعات المُرسِل، الذي يزداد في كل مرة تُنفَّذ فيها دفعة للمُرسِل،
ويُستخدَم لاختيار شريحة خصم الحجم المناسبة. تُرجِع `0` لمُرسِل بلا مدفوعات
بعد.

**المعاملات:**
- `sender: Address` - عنوان المُرسِل

**القيمة المُرجَعة:** `u32`

#### `get_volume_tiers`
إرجاع جدول شرائح خصم الحجم المُهيَّأ كقائمة مرتَّبة من
`VolumeTier { volume_threshold, discount_bps }`. تُرجِع `Vec` فارغًا إذا لم
تُضبَط أي شريحة.

**القيمة المُرجَعة:** `Vec<VolumeTier>`

#### `get_escrow`
استرجاع سجل الضمان الكامل.

**المعاملات:**
- `delivery_id: u64` - معرّف التوصيل

**القيمة المُرجَعة:** `EscrowRecord`

**الأخطاء:**
- `DeliveryNotFound` - لا يوجد ضمان لهذا التوصيل

#### `has_escrow`
التحقق مما إذا كان سجل ضمان موجودًا لتوصيل دون إطلاق خطأ (المشكلة #312).

**المعاملات:**
- `delivery_id: u64` - معرّف التوصيل

**القيمة المُرجَعة:** `bool` — `true` إذا وُجد سجل، و`false` خلاف ذلك

**التفويض:** غير مطلوبة

**ملاحظات:**
- لا تُطلِق خطأً أبدًا لمعرّف غير معروف — استخدم هذه الدالة لحماية استدعاءات
  `get_escrow` عندما لا يكون المستدعي متأكدًا من إنشاء الضمان.
- سلوك `get_escrow` دون تغيير: لا يزال يُطلِق خطأً بـ `DeliveryNotFound`
  للسجلّات المفقودة.

#### `create_escrows_batch`
إنشاء ضمانات متعددة في معاملة واحدة (حتى 100 في الدُفعة الواحدة). يُطبِّق
نفس التحقق من الرمز والمبلغ كما في `create_escrow`.

**المعاملات:**
- `sender: Address` - المُرسِل المموِّل لجميع الضمانات
- `recipient: Address` - مستلِم التوصيل (مشترك للجميع)
- `token: Address` - الرمز لجميع الضمانات؛ يجب أن يطابق الرمز المُهيَّأ في البروتوكول
- `escrow_list: Vec<(u64, Address, i128, Option<u64>)>` — صفوف (delivery_id, driver, amount, fleet_id)

**التفويض:** المُرسِل

**القيمة المُرجَعة:** `u32` — عدد الضمانات المُنشَأة

**الأخطاء:**
- `InvalidToken` - الرمز لا يطابق الرمز المُهيَّأ في البروتوكول
- `InvalidAmount` - مبلغ أي عنصر ليس موجبًا
- `DuplicateDelivery` - يوجد ضمان بالفعل لأي معرّف توصيل
- `BatchTooLarge` - حجم الدُفعة يتجاوز 100

**الأحداث:** `escrow_funded` (مرة لكل ضمان)

> **هام — شرط تكامل:** صُمِّمت هذه الدالة لتقترن بـ
> `delivery_contract::create_deliveries_batch`. يجب أن تكون معرّفات التوصيل
> المُمرَّرة في `escrow_list` قد أُنشئت أولًا بواسطة `create_deliveries_batch`.
> استدعِ هذه الدالة بعد استلام معرّفات التوصيل من إنشاء الدُفعة، مُمرِّرًا
> صفوف (delivery_id, driver, amount, fleet_id) لكل توصيل يحتاج إلى دعم ضمان.

#### `get_escrows_by_sender`
الحصول على جميع معرّفات توصيل الضمان التي بدأها مُرسِل.

**المعاملات:**
- `sender: Address` - عنوان المُرسِل

**القيمة المُرجَعة:** `Vec<u64>` — قائمة معرّفات التوصيل

#### `get_escrows_by_recipient`
الحصول على جميع معرّفات توصيل الضمان لمستلِم.

**المعاملات:**
- `recipient: Address` - عنوان المستلِم

**القيمة المُرجَعة:** `Vec<u64>` — قائمة معرّفات التوصيل

#### `get_escrows_by_driver`
الحصول على جميع معرّفات توصيل الضمان المُسندة إلى سائق.

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `Vec<u64>` — قائمة معرّفات التوصيل
#### `get_escrows_page`
تعداد مقسَّم لصفحات عبر فهارس الضمان الثلاثة جميعًا. هذا هو الشكل العام وراء
`get_escrows_by_sender` / `get_escrows_by_recipient` /
`get_escrows_by_driver`؛ تُعادِل الثلاثة استدعاء هذه الدالة بـ
`offset = 0` و `limit = 100`.

**المعاملات:**
- `owner: Address` - المُرسِل أو المستلِم أو السائق الذي يُقرَأ فهرسه
- `kind: u32` - محدِّد الفهرس: `0` = المُرسِل، `1` = المستلِم، `2` = السائق
- `offset: u32` - فهرس أول سجل يُرجَع، يبدأ من صفر
- `limit: u32` - أقصى عدد سجلّات يُرجَع؛ يُحَد بصمت عند `100`

**التفويض:** غير مطلوبة

**القيمة المُرجَعة:** `Vec<u64>` — قائمة معرّفات التوصيل، فارغة عندما يتجاوز
`offset` نهاية الفهرس

**الأخطاء:** لا شيء — مالك غير معروف أو `offset` خارج النطاق يُنتِج متجهًا
فارغًا بدلًا من إطلاق خطأ

**مثال:**
```rust
// Second page of 25 escrows for a recipient.
let page: Vec<u64> = escrow_contract.get_escrows_page(&recipient, &1, &25, &25);
```

#### `get_untracked_balance`
عرض للقراءة فقط لمبلغ `token` الذي يحتفظ به العقد و**لا** يدعمه أي سجل ضمان،
دون تنفيذ عملية كنس (sweep).

الرصيد غير المتتبَّع = رصيد رمز العقد − `get_total_locked`. تُرجِع `0` عندما
يكون الرصيد أقل من أو يساوي `total_locked`، أي أنه لا يوجد شيء لكنسه.

**المعاملات:**
- `token: Address` - الرمز المراد فحصه

**التفويض:** غير مطلوبة

**القيمة المُرجَعة:** `i128` — المبلغ غير المتتبَّع، `0` عندما لا يوجد شيء غير متتبَّع

**ملاحظات:**
- استخدم هذه الدالة للتحقق من المبلغ قبل استدعاء
  [`sweep_untracked_balance`](#sweep_untracked_balance)، ولمراقبة ملاءة
  العقد — قيمة غير صفرية باستمرار تشير إلى أموال صُنِّفت خطأً بواسطة ترحيل
  أو ترقية سابقة (المشكلة #188).
- هذه أداة مراقبة فقط؛ لا تُحرِّك أي أموال.

**مثال:**
```rust
let untracked: i128 = escrow_contract.get_untracked_balance(&token_address);
```

#### `sweep_untracked_balance`
كنس الرصيد غير المتتبَّع لـ `token` إلى محفظة خزينة، مقتصر على المسؤول. المبلغ
المُحوَّل هو `رصيد العقد − get_total_locked`؛ تبقى الضمانات المتتبَّعة
بواسطة العقد دون مساس.

**المعاملات:**
- `admin: Address` - مسؤول العقد؛ يجب أن يُخوِّل المعاملة
- `token: Address` - الرمز الذي يُكنَس رصيده غير المتتبَّع
- `recipient: Address` - محفظة الخزينة المستلِمة للأموال المكنوسة

**التفويض:** المسؤول فقط

**القيمة المُرجَعة:** `i128` — المبلغ المكنوس، أو `0` عندما لا يحتفظ العقد
بشيء يتجاوز ضماناته المتتبَّعة (وفي هذه الحالة لا يحدث أي تحويل)

**الأخطاء:**
- `Unauthorized` - `admin` ليس مسؤول العقد
- `ProtocolPaused` - البروتوكول متوقف مؤقتًا؛ الكنس غير متاح

**الأحداث:** `untracked_balance_swept` — `(token, amount_swept, recipient)`

**ملاحظات:**
- تأكَّد دائمًا من المبلغ باستخدام
  [`get_untracked_balance`](#get_untracked_balance) أولًا؛ الكنس لا رجعة فيه.
- إرجاع `0` هو عملية ناجحة لا تأثير لها، وليس خطأً.

**مثال:**
```rust
let swept: i128 = escrow_contract.sweep_untracked_balance(
    &admin_address,
    &token_address,
    &treasury_address
);
```



---

## عقد التوصيل

يدير دورة حياة التوصيل والبيانات اللوجستية الوصفية.

### التهيئة

#### `init`
تهيئة عقد التوصيل.

**المعاملات:**
- `admin: Address` - حساب المسؤول
- `escrow_contract: Address` - مرجع عقد الضمان

**التفويض:** ناشر العقد

### عمليات التوصيل

#### `create_delivery`
إنشاء طلب توصيل جديد.

**المعاملات:**
- `sender: Address` - المُرسِل المُنشِئ للتوصيل
- `recipient: Address` - مستلِم التوصيل
- `metadata: DeliveryMetadata` - التفاصيل اللوجستية

**التفويض:** المُرسِل

**القيمة المُرجَعة:** `DeliveryId`

**التحقق:** يجب أن يحتوي كل من `origin` و `destination` على 2–256 بايت.

**الأحداث:** `delivery_created`

**تغييرات الحالة:**
- زيادة عدّاد التوصيل
- تخزين سجل التوصيل بحالة Pending
- ضبط الطابع الزمني للإنشاء

**مثال:**
```rust
use shared_types::{DeliveryMetadata, CargoDescriptor, CargoCategory};

let metadata = DeliveryMetadata {
    delivery_id: 1,
    origin: String::from_str(&env, "New York"),
    destination: String::from_str(&env, "Los Angeles"),
    cargo_description: CargoDescriptor {
        weight_grams: 50000,
        category: CargoCategory::Electronics,
        fragile: true,
    },
    created_at: env.ledger().timestamp(),
    estimated_delivery: env.ledger().timestamp() + 86400 * 3,
};

let delivery_id = delivery_contract.create_delivery(
    &sender,
    &recipient,
    &metadata
);
```

#### `assign_driver`
إسناد سائق إلى توصيل.

**المعاملات:**
- `caller: Address` - المسؤول أو السائق الذي يُسنِد نفسه
- `delivery_id: DeliveryId` - معرّف التوصيل
- `driver: Address` - السائق المراد إسناده

**التفويض:** المسؤول أو السائق (الإسناد الذاتي)

**الأخطاء:**
- `NotAuthorized` - المستدعي ليس المسؤول ولا السائق
- `DeliveryNotFound` - معرّف توصيل غير صالح
- `InvalidState` - التوصيل ليس في حالة Pending
- `ProviderNotFound` - فرض التحقق من KYC مُفعَّل، وعقد الهوية مُهيَّأ، ولا يملك السائق أي ملف تعريف
- `Unauthorized` - فرض التحقق من KYC مُفعَّل و`driver.kyc_verified` تساوي `false`

**الأحداث:** `driver_assigned`

**تغييرات الحالة:**
- ضبط `delivery.driver` إلى العنوان المحدَّد
- تحديث الحالة إلى Active

**بوابة KYC (المشكلة #314):**
عندما تكون `require_kyc` تساوي `true` (مضبوطة عبر `set_require_kyc`)
**و**يكون عقد الهوية مُهيَّأ، تستدعي `assign_driver` عبر العقود الدالتين
`identity_reputation_contract::has_driver_profile` و `get_driver_profile`
للتأكد من وجود السائق وأن `kyc_verified = true`. تُتخطَّى البوابة بصمت عندما
لا يكون أي عقد هوية مُهيَّأ، لذا فإن عمليات النشر التي لم تربطه تستمر في
العمل حتى مع ضبط العلم. الافتراضي هو `false` (البوابة معطَّلة)، وهو ما
يحافظ على جميع التدفقات القائمة.

**مثال:**
```rust
delivery_contract.assign_driver(
    &admin,
    &delivery_id,
    &driver
);
```

#### `set_require_kyc`
تفعيل أو تعطيل بوابة KYC على `assign_driver` (المشكلة #314).

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `required: bool` - `true` لتفعيل فرض KYC، `false` للتعطيل

**التفويض:** المسؤول فقط

**الأحداث:** `require_kyc_updated`

**ملاحظات:**
- الافتراضي هو `false` (الفرض معطَّل). تبقى التدفقات القائمة دون تأثير حتى
  يُفعِّلها مسؤول صراحةً.
- تُتخطَّى البوابة بصمت عندما لا يكون أي عقد هوية مُهيَّأ، حتى عندما تكون
  `required` تساوي `true`.

#### `get_require_kyc`
إرجاع إعداد فرض KYC الحالي (المشكلة #314).

**المعاملات:** لا شيء

**القيمة المُرجَعة:** `bool` — `true` إذا كانت `assign_driver` تفرض التحقق من KYC

**التفويض:** غير مطلوبة

#### `mark_in_transit`
يُحدِّد السائق التوصيل كقيد النقل فعليًا.

**المعاملات:**
- `driver: Address` - عنوان السائق
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** السائق المُسنَد فقط

**الأخطاء:**
- `NotAuthorized` - المستدعي ليس السائق المُسنَد
- `InvalidState` - التوصيل ليس في حالة Active

**الأحداث:** `DeliveryInTransit`

**تغييرات الحالة:**
- تحديث الحالة إلى InTransit
- تسجيل الطابع الزمني transit_started_at

**مثال:**
```rust
delivery_contract.mark_in_transit(&driver, &delivery_id);
```

#### `confirm_delivery`
يؤكِّد المستلِم نجاح التوصيل.

**المعاملات:**
- `recipient: Address` - عنوان المستلِم
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** المستلِم فقط

**الأخطاء:**
- `NotAuthorized` - المستدعي ليس المستلِم
- `InvalidState` - التوصيل ليس في حالة InTransit
- `EscrowNotConfigured` - عقد الضمان غير مضبوط

**الأحداث:** `delivery_confirmed`

**تغييرات الحالة:**
- تحديث الحالة إلى Delivered
- تسجيل الطابع الزمني delivered_at
- استدعاء escrow_contract.release_escrow
- زيادة deliveries_completed الخاصة بالسائق
- زيادة reputation_score الخاصة بالسائق

**مثال:**
```rust
delivery_contract.confirm_delivery(&recipient, &delivery_id);
```

#### `cancel_delivery`
يُلغي المُرسِل توصيلًا.

**المعاملات:**
- `sender: Address` - عنوان المُرسِل
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** المُرسِل فقط

**الأخطاء:**
- `NotAuthorized` - المستدعي ليس المُرسِل
- `InvalidState` - انتقال حالة غير صالح

**الأحداث:** `delivery_cancelled`

**تغييرات الحالة:**
- تحديث الحالة إلى Cancelled
- استدعاء escrow_contract.refund_escrow

**مثال:**
```rust
delivery_contract.cancel_delivery(&sender, &delivery_id);
```

#### `raise_dispute`
يُسجِّل نزاعًا ويُوقِف الضمان مؤقتًا. **ليست نقطة دخول للمستخدم** — تُستدعى
حصريًا من قِبل `dispute_resolution_contract::raise_dispute`، التي تُوثِّق
الطرف البشري وتُنشئ `DisputeCase` أولًا.

**المعاملات:**
- `caller: Address` - يجب أن يكون `dispute_resolution_contract` المُهيَّأ
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** عقد `dispute_resolution_contract` المُهيَّأ فقط، المضبوط عبر
`set_dispute_resolution_contract` (المشكلة #444).

**الأخطاء:**
- `NotInitialized` - لا يوجد عقد نزاع مُهيَّأ
- `Unauthorized` - المستدعي ليس عقد النزاع المُهيَّأ
- `InvalidState` - لا يمكن الانتقال إلى Disputed
- `ProtocolPaused` - عقد الضمان يُبلِّغ عن إيقاف على مستوى البروتوكول

**الأحداث:** `delivery_disputed`

**تغييرات الحالة:**
- تحديث الحالة إلى Disputed
- استدعاء escrow_contract.raise_dispute لإيقاف الأموال مؤقتًا

**مثال:**
```rust
delivery_contract.raise_dispute(&dispute_contract_address, &delivery_id);
```

#### `reclaim_delivery_expired_escrow`
نقطة دخول بلا إذن تسترد ضمانًا منتهي الصلاحية **و**تنقل التوصيل إلى
`Cancelled` في معاملة واحدة، مُبقيةً السجلَّين متزامنَين.

**المعاملات:**
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** غير مطلوبة — يمكن لأي شخص استدعاء هذه الدالة

**القيمة المُرجَعة:** لا شيء

**الأخطاء:**
- `DeliveryNotFound` - لا يوجد توصيل لـ `delivery_id`
- `InvalidState` - التوصيل ليس في حالة يكون الانتقال منها إلى `Cancelled`
  قانونيًا (`Pending` أو `Active` أو `InTransit`)
- `NotInitialized` - لم يُهيَّأ أي عقد ضمان
- بالإضافة إلى كل خطأ تُطلِقه `escrow_contract::reclaim_expired_escrow`،
  التي تُستدعى أولًا: `InvalidState` (الضمان ليس `Locked` أو لم تنقضِ مهلته
  بعد) و `ProtocolPaused`

**الأحداث:** `delivery_cancelled`

**تغييرات الحالة:**
- استدعاء `escrow_contract::reclaim_expired_escrow`، لاسترداد المُرسِل
- تحديث حالة التوصيل إلى `Cancelled`

**ملاحظات:**
- يعمل استدعاء الضمان **قبل** كتابة الحالة المحلية. إذا تراجع، يبقى سجل
  التوصيل دون مساس، لذا فإن استردادًا فاشلًا لا يُزامِن العقدين بشكل خاطئ
  أبدًا.
- `InTransit → Cancelled` انتقال قانوني تحديدًا لكي يمكن تنظيف توصيل قيد
  النقل انتهت صلاحية ضمانه (المشكلة #300).
- بعد استدعاء ناجح، تُبلِّغ `get_combined_state` عن `Cancelled` +
  `Refunded`.

**مثال:**
```rust
// Anyone can clean up after an expired, in-transit delivery.
delivery_contract.reclaim_delivery_expired_escrow(&delivery_id);
```

#### `set_escrow_contract`
توجيه عقد التوصيل إلى عقد الضمان الذي ينبغي أن يستدعيه. على عكس عنوان الضمان
المُمرَّر إلى `init`، يمكن إعادة توجيه هذا لاحقًا، وهذه هي الطريقة التي يُعتمَد
بها عقد ضمان مُعاد نشره دون إعادة نشر التوصيلات. يقترح هذا الاستدعاء عنوانًا
جديدًا؛ يتغيَّر العنوان النشط فقط بعد ثلاثة أيام واستدعاء منفصل
لـ `confirm_escrow_contract`.

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `escrow_contract: Address` - عنوان عقد الضمان المراد استخدامه

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا

**الأحداث:** `escrow_contract_change_proposed`؛ يُصدِر التأكيد حدث تحديث
الضمان الحالي.

#### `confirm_escrow_contract`
تطبيق عقد الضمان المعلَّق بعد فترة مراجعته ذات الثلاثة أيام.

**المعاملات:** لا شيء

**التفويض:** بلا إذن بعد وقت تفعيل الاقتراح

**ملاحظات:**
- الضمانات القائمة غير متأثرة؛ يتغيَّر فقط العنوان المُستخدَم للاستدعاءات
  المستقبلية عبر العقود.
- اقرأ القيمة الحالية مرة أخرى عبر
  [`get_escrow_contract`](#get_escrow_contract).

**مثال:**
```rust
delivery_contract.set_escrow_contract(&admin, &escrow_address);
```

#### `validate_transition`
دالة مساعدة خالصة (pure) تُبلِّغ عمّا إذا كان انتقال حالة توصيل مسموحًا به
وفق آلة حالة البروتوكول. لا تُحرِّك أي حالة وليست نقطة دخول على السلسلة —
تُصدَّر للمحاكاة خارج السلسلة وللاستخدام الداخلي من قِبل الدوال المُغيِّرة
للحالة.

**المعاملات:**
- `from: DeliveryStatus` - الحالة الحالية
- `to: DeliveryStatus` - الحالة التالية المطلوبة

**القيمة المُرجَعة:** `Result<(), FaniLabError>` — `Ok(())` عندما يكون
الانتقال قانونيًا، و`Err(FaniLabError::InvalidState)` خلاف ذلك

**الانتقالات المسموح بها:**

| من | إلى |
|------|----|
| `Pending` | `Active`, `Cancelled` |
| `Active` | `InTransit`, `Disputed`, `Cancelled` |
| `InTransit` | `Delivered`, `Disputed`, `Cancelled` |
| `Delivered` | `Disputed` |
| `Disputed` | `Delivered` (عبر حل النزاع فقط) |
| `Disputed` | `Resolved` (يُطبِّق حل النزاع استردادًا أو دفعًا أو تقسيمًا) |
| `Cancelled`, `Resolved` | لا شيء (حالات نهائية) |

**مثال:**
```rust
use delivery_contract::validate_transition;
use shared_types::DeliveryStatus;

// Ok(()) — the transition is permitted.
let permitted = validate_transition(DeliveryStatus::Active, DeliveryStatus::InTransit);
```

### دوال الاستعلام

#### `get_delivery`
استرجاع سجل التوصيل الكامل.

**المعاملات:**
- `delivery_id: DeliveryId` - معرّف التوصيل

**القيمة المُرجَعة:** `DeliveryRecord`

**الأخطاء:**
- `DeliveryNotFound` - معرّف توصيل غير صالح

#### `update_delivery_metadata`
تحديث البيانات الوصفية لتوصيل بينما لا يزال في حالة `Pending` وبواسطة
المُرسِل الأصلي فقط.

**المعاملات:**
- `sender: Address` - المُرسِل الأصلي للتوصيل
- `delivery_id: DeliveryId` - معرّف التوصيل
- `metadata: DeliveryMetadata` - حمولة البيانات الوصفية البديلة

**التفويض:** المُرسِل فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المُرسِل
- `InvalidState` - التوصيل ليس `Pending`
- `InvalidMetadata` - البيانات الوصفية البديلة فشلت في التحقق، بما في ذلك
  عندما يكون `origin` أو `destination` أقصر من 2 بايت أو أطول من 256 بايت
- `DeliveryNotFound` - لا يوجد توصيل لهذا المعرّف

**الأحداث:** `delivery_metadata_updated`

#### `get_combined_state`
إرجاع سجل التوصيل، وسجل الضمان، وعلم تزامن لنفس معرّف التوصيل.

**المعاملات:**
- `delivery_id: DeliveryId` - معرّف التوصيل

**القيمة المُرجَعة:** `(DeliveryRecord, EscrowRecord, bool)`

**الدلالات:**
- `true` تعني أن حالتَي التوصيل والضمان تطابقان ثوابت البروتوكول
- `false` تشير إلى عدم تطابق مثل توصيل `Disputed` مع ضمان غير مُوقَف مؤقتًا،
  أو توصيل `Cancelled` ضمانه ليس `Refunded`

**أمثلة على أزواج متزامنة:**
- `Pending` ↔ `Locked`
- `Active` ↔ `Locked`
- `InTransit` ↔ `Locked`
- `Delivered` ↔ `Holdback` أو `Released`
- `Disputed` ↔ `Paused`
- `Resolved` ↔ `Refunded` أو `Released` أو `Split`
- `Cancelled` ↔ `Refunded`

#### `create_deliveries_batch`
إنشاء توصيلات متعددة في معاملة واحدة (حتى 100 في الدُفعة الواحدة).

**المعاملات:**
- `sender: Address` - المُرسِل المُنشِئ لجميع التوصيلات
- `recipient: Address` - المستلِم لجميع التوصيلات (مشترك)
- `metadata_list: Vec<DeliveryMetadata>` — البيانات الوصفية لكل توصيل

**التفويض:** المُرسِل

**القيمة المُرجَعة:** `Vec<DeliveryId>` — قائمة معرّفات التوصيل المُنشَأة

**الأخطاء:**
- `BatchTooLarge` - قائمة البيانات الوصفية تتجاوز 100 عنصر

**الأحداث:** `delivery_created` (مرة لكل توصيل)

**تغييرات الحالة:**
- زيادة عدّاد التوصيل لكل توصيل
- تخزين سجلّات التوصيل بحالة Pending
- تحديث الفهارس الثانوية للمُرسِل والمستلِم

> **هام — شرط تكامل:** تُنشئ هذه الدالة سجلّات توصيل فقط؛ ولا **تُنشئ**
> ضمانات. يجب تنفيذ إنشاء الضمان كعملية منفصلة باستخدام
> `escrow_contract::create_escrows_batch`. يجب اقتران العمليتين بالتسلسل:
>
> 1. استدعِ `create_deliveries_batch` ← تُرجِع `Vec<DeliveryId>`
> 2. استدعِ `escrow_contract::create_escrows_batch` بمعرّفات التوصيل
>    المُرجَعة وصفوف (driver, amount)
>
> ستفشل التوصيلات بلا ضمانات عند إسناد السائق أو مراحل التأكيد بأخطاء
> `DeliveryNotFound`. يوجد قيد الترتيب هذا لأن معرّفات التوصيل يجب أن تكون
> معروفة قبل أن تتمكن الضمانات من الإشارة إليها.

#### `get_deliveries_by_sender`
الحصول على جميع معرّفات التوصيل التي بدأها مُرسِل.

**المعاملات:**
- `sender: Address` - عنوان المُرسِل

**القيمة المُرجَعة:** `Vec<DeliveryId>` — قائمة معرّفات التوصيل

#### `get_deliveries_by_recipient`
الحصول على جميع معرّفات التوصيل لمستلِم معيّن.

**المعاملات:**
- `recipient: Address` - عنوان المستلِم

**القيمة المُرجَعة:** `Vec<DeliveryId>` — قائمة معرّفات التوصيل

#### `get_deliveries_page`
تعداد مقسَّم لصفحات عبر فهارس التوصيل الثلاثة جميعًا. هذا هو الشكل العام وراء
`get_deliveries_by_sender` / `get_deliveries_by_recipient` /
`get_deliveries_by_driver`؛ تُعادِل الثلاثة استدعاء هذه الدالة بـ
`offset = 0` و `limit = 100`.

**المعاملات:**
- `owner: Address` - المُرسِل أو المستلِم أو السائق الذي يُقرَأ فهرسه
- `kind: u32` - محدِّد الفهرس: `0` = المُرسِل، `1` = المستلِم، `2` = السائق
- `offset: u32` - فهرس أول سجل يُرجَع، يبدأ من صفر
- `limit: u32` - أقصى عدد سجلّات يُرجَع؛ يُحَد بصمت عند `100`

**التفويض:** غير مطلوبة

**القيمة المُرجَعة:** `Vec<DeliveryId>` — قائمة معرّفات التوصيل، فارغة عندما
يتجاوز `offset` نهاية الفهرس

**الأخطاء:** لا شيء — مالك غير معروف أو `offset` خارج النطاق يُنتِج متجهًا
فارغًا بدلًا من إطلاق خطأ

**مثال:**
```rust
// Second page of 50 deliveries assigned to a driver.
let page: Vec<DeliveryId> =
    delivery_contract.get_deliveries_page(&driver, &2, &50, &50);
```

#### `get_driver_profile`
الحصول على إحصاءات السائق وسمعته.

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `DriverProfile`

#### `get_escrow_contract`
إرجاع عنوان escrow_contract الذي هُيِّئ به عقد التوصيل هذا.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ

#### `get_identity_reputation_contract`
إرجاع عنوان identity_reputation_contract المُهيَّأ، إن وُجد.

**القيمة المُرجَعة:** `Option<Address>`

---

## عقد حل النزاعات

يدير دورة الحياة الكاملة لنزاعات التوصيل — تقديم الأدلة، وأحكام الحل،
والاستدعاءات عبر العقود لتجميد/الإفراج عن أموال الضمان ومعاقبة سمعة السائق.

### الأنواع

#### `DisputeStatus`
```rust
pub enum DisputeStatus {
    Open,             // Dispute raised, awaiting admin verdict
    ResolvedRefund,   // Admin resolved: funds returned to sender
    ResolvedPayout,   // Admin resolved: funds released to driver
    Split,            // Admin resolved: funds split between parties
}
```

#### `EvidenceEntry`
```rust
pub struct EvidenceEntry {
    pub submitter: Address,     // Party that submitted this hash
    pub hash:      BytesN<32>,  // SHA-256 hash of the evidence document/image
}
```

#### `DisputeCase`
```rust
pub struct DisputeCase {
    pub delivery_id:     DeliveryId,
    pub status:          DisputeStatus,
    pub raised_at:       u64,
    pub raised_by:       Address,
    pub evidence_hashes: Vec<EvidenceEntry>,  // recorded with the submitting party
    pub resolved_at:     Option<u64>,
    pub resolved_by:     Option<Address>,
}
```

### التهيئة

#### `init`
تهيئة عقد حل النزاعات.

**المعاملات:**
- `admin: Address` - عنوان المسؤول الأولي
- `delivery_contract: Address` - عنوان عقد التوصيل
- `escrow_contract: Address` - عنوان عقد الضمان
- `dispute_time_limit: u64` - الثواني بعد التوصيل التي يمكن خلالها رفع نزاع (من يوم إلى 365 يومًا)
- `dispute_resolution_limit: u64` - الثواني التي يمكن أن يبقى فيها نزاع `Open` قبل أن يستطيع أي طرف استدعاء `force_resolve_dispute` (من يوم إلى 365 يومًا)

**التفويض:** ناشر العقد

**الأخطاء:**
- `AlreadyInitialized` - العقد مُهيَّأ بالفعل
- `InvalidState` - إحدى نافذتَي النزاع خارج نطاق اليوم الواحد إلى 365 يومًا

### عمليات المسؤول

#### `add_admin`
اقتراح أو تأكيد إضافة وسيط (mediator). يُنشئ أول استدعاء من مسؤول حالي
اقتراحًا معلَّقًا؛ يجب أن يستدعي مسؤول حالي مختلف `add_admin` بنفس المُرشَّح
للموافقة عليه. أثناء التمهيد الأولي (bootstrap)، يستدعي المسؤول المُرشَّح
بدلًا من ذلك `accept_admin` لتأكيد الإضافة الأولى.

**المعاملات:**
- `caller: Address` - المسؤول الحالي
- `new_admin: Address` - العنوان المراد ترقيته

**التفويض:** مسؤول قائم؛ يجب أن تأتي الموافقة من مسؤولَين حاليَّين مختلفَين، باستثناء تمهيد يؤكِّده المُرشَّح نفسه

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `LimitExceeded` - قائمة المسؤولين تحمل بالفعل `MAX_ADMINS` (50) إدخالًا
- `InvalidState` - المسؤول نفسه يحاول الموافقة على اقتراحه الخاص، أو المُرشَّح مسؤول بالفعل

**مثال:**
```rust
dispute_contract.add_admin(&first_admin, &new_admin); // proposal
dispute_contract.add_admin(&second_admin, &new_admin); // confirmation
```

#### `accept_admin`
تأكيد أول وسيط إضافي أثناء التمهيد الأولي. يجب أن يُخوِّل المُرشَّح
الاستدعاء، وهذا المسار متاح فقط بينما المسؤول الأصلي هو المسؤول الحالي
الوحيد.

```rust
dispute_contract.add_admin(&initial_admin, &new_admin);
dispute_contract.accept_admin(&new_admin);
```

#### `remove_admin`
اقتراح أو تأكيد إزالة وسيط. يجب أن يؤكِّد مسؤول حالي مختلف نفس الإزالة
باستدعاء ثانٍ لـ `remove_admin`.

**المعاملات:**
- `caller: Address` - المسؤول الحالي الذي يُنفِّذ الإزالة
- `old_admin: Address` - العنوان المراد تنزيل رتبته

**التفويض:** مسؤولان حاليّان مختلفان

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `InvalidState` - الهدف ليس مسؤولًا، أو ستتم إزالة المسؤول الأخير، أو المسؤول نفسه يحاول الموافقة على اقتراحه الخاص

**مثال:**
```rust
dispute_contract.remove_admin(&first_admin, &old_admin); // proposal
dispute_contract.remove_admin(&second_admin, &old_admin); // confirmation
```

#### `set_identity_reputation_contract`
تهيئة عنوان عقد الهوية/السمعة المُستخدَم لعقوبات السمعة.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `reputation_contract: Address` - عنوان عقد سمعة الهوية

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا

#### `set_escrow_contract`
إعادة توجيه عقد الضمان الذي يستدعيه عقد التوصيل هذا عبر العقود لكل عملية
مدعومة بضمان (التمويل، الاسترداد، الإفراج، النزاعات). أُضيفت في المشكلة
#443 — كان العنوان سابقًا ثابتًا عند `init`، لذا كانت أي ترقية للضمان تفرض
إعادة نشر هذا العقد وكل سجل توصيل معه.

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `escrow_contract: Address` - عنوان عقد الضمان الجديد

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا

#### `set_dispute_resolution_contract`
تهيئة عقد حل النزاعات الذي هو المستدعي الوحيد المسموح له بنقل توصيل إلى
`Disputed` (المشكلة #444).

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `dispute_contract: Address` - عنوان عقد حل النزاعات

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا

#### `get_dispute_resolution_contract`
إرجاع عنوان عقد حل النزاعات المُهيَّأ، أو `None` عند عدم ضبطه.

#### `set_dispute_reputation_penalty`
ضبط عقوبة السمعة الثابتة للسائق المُطبَّقة عندما يُحل نزاع لصالح المُرسِل.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `penalty: u32` - قيمة العقوبة الجديدة (يجب ألا تتجاوز `MAX_DISPUTE_REPUTATION_PENALTY`)

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `InvalidState` - العقوبة الجديدة تتجاوز الحد الأقصى المُهيَّأ

#### `set_dispute_reputation_reward`
ضبط رصيد السمعة الثابت للسائق المُمنوح عندما يُحل نزاع لصالح السائق
(`resolve_dispute_pay_driver`).

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `reward: u32` - قيمة المكافأة الجديدة (يجب ألا تتجاوز `MAX_DISPUTE_REPUTATION_PENALTY`)

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `InvalidState` - المكافأة الجديدة تتجاوز الحد الأقصى المُهيَّأ

**الأحداث:** `dispute_reward_updated` - `(caller, old_reward, reward)`

#### `set_dispute_split_penalty`
ضبط عقوبة السمعة الثابتة للسائق المُطبَّقة عند تقسيم نزاع
(`resolve_dispute_split_funds`).

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `penalty: u32` - قيمة العقوبة الجديدة (يجب ألا تتجاوز `MAX_DISPUTE_REPUTATION_PENALTY`)

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `InvalidState` - العقوبة الجديدة تتجاوز الحد الأقصى المُهيَّأ

**الأحداث:** `dispute_split_penalty_updated` - `(caller, old_penalty, penalty)`

#### `set_dispute_resolution_limit`
ضبط نافذة الحل التلقائي للنزاع.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `new_limit: u64` - حد حل النزاع الجديد بالثواني

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `InvalidState` - `new_limit` خارج نطاق 86400 إلى 31536000 ثانية (من يوم إلى 365 يومًا)

#### `update_dispute_time_limit`
تحديث نافذة النزاع بعد التوصيل.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `new_limit: u64` - الحد الزمني الجديد بالثواني

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `InvalidState` - `new_limit` خارج نطاق 86400 إلى 31536000 ثانية (من يوم إلى 365 يومًا)

### دوال الاستعلام

#### `is_admin`
التحقق مما إذا كان عنوان يملك صلاحيات المسؤول.

**المعاملات:**
- `admin: Address` - العنوان المراد الاستعلام عنه

**القيمة المُرجَعة:** `bool`

#### `get_delivery_contract`
إرجاع عنوان عقد التوصيل المُهيَّأ.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ

#### `get_escrow_contract`
إرجاع عنوان عقد الضمان المُهيَّأ.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ

#### `get_identity_reputation_contract`
إرجاع عنوان عقد الهوية/السمعة المُهيَّأ.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - عنوان عقد الهوية غير مضبوط

#### `get_dispute_time_limit`
إرجاع الحد الزمني للنزاع بالثواني.

**القيمة المُرجَعة:** `u64`

#### `list_admins`
سرد مسؤولي حل النزاعات الحاليين.

**القيمة المُرجَعة:** `Vec<Address>`

#### `get_dispute_reputation_penalty`
إرجاع عقوبة سمعة النزاع المُهيَّأة. إذا لم تُضبَط، يرجع العقد إلى الافتراضي البالغ 10 نقاط.

**القيمة المُرجَعة:** `u32`

#### `get_dispute_reputation_reward`
إرجاع مكافأة السائق المُهيَّأة لحكم نزاع لصالح السائق. إذا لم تُضبَط، يرجع العقد إلى الافتراضي البالغ 5 نقاط.

**القيمة المُرجَعة:** `u32`

#### `get_dispute_split_penalty`
إرجاع عقوبة السائق المُهيَّأة لحكم نزاع مُقسَّم. إذا لم تُضبَط، يرجع العقد إلى الافتراضي البالغ 5 نقاط.

**القيمة المُرجَعة:** `u32`

#### `get_dispute_resolution_limit`
إرجاع مهلة الحل القسري المُستخدَمة بواسطة `force_resolve_dispute`.

**القيمة المُرجَعة:** `u64`

#### `get_dispute`
استرجاع سجل نزاع كامل حسب معرّف التوصيل.

**المعاملات:**
- `delivery_id: DeliveryId` - معرّف التوصيل

**القيمة المُرجَعة:** `DisputeCase`

**الأخطاء:**
- `DeliveryNotFound` - لا يوجد نزاع لهذا التوصيل

#### `has_dispute`
التحقق مما إذا كان سجل نزاع موجودًا لتوصيل دون إطلاق خطأ (المشكلة #312).

**المعاملات:**
- `delivery_id: DeliveryId` - معرّف التوصيل

**القيمة المُرجَعة:** `bool` — `true` إذا وُجد سجل، و`false` خلاف ذلك

**التفويض:** غير مطلوبة

**ملاحظات:**
- لا تُطلِق خطأً أبدًا لمعرّف غير معروف — استخدم هذه الدالة لحماية استدعاءات `get_dispute`.
- سلوك `get_dispute` دون تغيير: لا يزال يُطلِق خطأً بـ `DeliveryNotFound` للسجلّات المفقودة.

#### `get_disputes_page`
تعداد كل النزاعات حسب إزاحة الصفحة (المشكلة #313). تُرجِع معرّفات التوصيل
بترتيب وقت الرفع؛ حُلّ كلًّا منها إلى سجل كامل عبر `get_dispute`. يمكن
للمستدعين التصفية حسب `DisputeCase.status` لفصل `Open` عن النزاعات
المحلولة.

**المعاملات:**
- `offset: u32` - موضع البداية في فهرس التعداد، يبدأ من صفر
- `limit: u32` - أقصى عدد معرّفات يُرجَع (بحد أقصى 100 لكل استدعاء)

**القيمة المُرجَعة:** `Vec<DeliveryId>`

**التفويض:** غير مطلوبة

**ملاحظات:**
- الفهرس إلحاقي فقط (append-only) ولا يُعاد ترتيبه أبدًا؛ الصفحات مستقرة عبر الاستدعاءات.
- التصفية حسب الحالة مسؤولية المستدعي. حمِّل كل `DisputeCase` عبر `get_dispute` وافحص `status` للعثور على الإدخالات `Open`.

#### `get_dispute_count`
إرجاع العدد الإجمالي للنزاعات المُسجَّلة على الإطلاق (متزايد باستمرار).
استخدمها مع `get_disputes_page` لتصفُّح الفهرس الكامل دون استدعاءات حارسة
(المشكلة #313).

**المعاملات:** لا شيء

**القيمة المُرجَعة:** `u32`

**التفويض:** غير مطلوبة

### دورة حياة النزاع

#### `raise_dispute`
فتح نزاع لتوصيل نشط أو قيد النقل أو سُلِّم مؤخرًا.

**المعاملات:**
- `caller: Address` - مُرسِل أو مستلِم التوصيل
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** مُرسِل أو مستلِم التوصيل

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المُرسِل ولا المستلِم
- `InvalidState` - التوصيل في حالة غير قابلة للنزاع، أو أُغلِقت نافذة النزاع بعد التوصيل
- `DuplicateDelivery` - يوجد نزاع بالفعل لهذا التوصيل

**الأحداث:** `dispute_raised`

**تغييرات الحالة:**
- إنشاء سجل `DisputeCase` بحالة `DisputeStatus::Open`
- استدعاء `delivery_contract.raise_dispute` لنقل التوصيل إلى `Disputed`
- استدعاء `escrow_contract.freeze_funds` لإيقاف الضمان مؤقتًا

#### `add_evidence_hash`
إرفاق تجزئة دليل SHA-256 بنزاع مفتوح.

**المعاملات:**
- `caller: Address` - المُرسِل أو المستلِم أو السائق الذي يقدِّم الدليل
- `delivery_id: DeliveryId` - معرّف التوصيل
- `evidence_hash: BytesN<32>` - تجزئة SHA-256 لمستند/صورة الدليل

**التفويض:** مُرسِل أو مستلِم أو سائق التوصيل

**الأخطاء:**
- `DeliveryNotFound` - لا يوجد نزاع لهذا التوصيل
- `InvalidState` - النزاع ليس في حالة `Open`، أو الطرف المستدعي قدَّم بالفعل نفس هذه التجزئة بالضبط
- `Unauthorized` - المستدعي ليس طرفًا في التوصيل
- `LimitExceeded` - الطرف المستدعي بلغ حصته القصوى البالغة 20 تجزئة دليل لهذا النزاع

**الأحداث:** `evidence_added`

**تغييرات الحالة:**
- إلحاق `EvidenceEntry { submitter: caller, hash: evidence_hash }` بـ
  `DisputeCase.evidence_hashes`. يُطبَّق سقف الـ20 تجزئة **لكل طرف مُرسِل
  على حدة**، بحيث لا يستطيع أي طرف استنفاد حصة طرف آخر أو حرمان الطرف
  المقابل.

#### `resolve_dispute_refund_sender`
حكم المسؤول: استرداد كامل للمُرسِل. يُطبِّق عقوبة سمعة على السائق.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** المسؤول فقط

تتطلب الضمانات التي تبلغ 1,000,000 وحدة رمز خام فأكثر موافقة مسؤولَين
مختلفَين على نفس الحكم. يُسجِّل الاستدعاء الأول الحكم المُقترَح دون تحريك
أموال؛ يجب أن يستدعي مسؤول مختلف نفس نقطة دخول الحل بنفس الحكم لتنفيذه.
تستمر أحكام الضمانات ذات القيمة الأقل في التنفيذ من الاستدعاء الأول.

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `DeliveryNotFound` - لا يوجد نزاع لهذا التوصيل
- `InvalidState` - النزاع ليس في حالة `Open`
- `ProviderNotFound` - لا يوجد سائق مُسنَد للتوصيل

**الأحداث:** `dispute_resolved_refund`

**تغييرات الحالة:**
- ضبط `DisputeCase.status` إلى `ResolvedRefund`
- استدعاء `identity_reputation_contract.decrease_reputation` (−10 نقاط، إن كان مُهيَّأ)
- استدعاء `escrow_contract.resolve_dispute` بـ `release_to_driver = false`

**مثال:**
```rust
dispute_contract.resolve_dispute_refund_sender(&admin, &delivery_id);
```

#### `resolve_dispute_pay_driver`
حكم المسؤول: دفع كامل للسائق.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `DeliveryNotFound` - لا يوجد نزاع لهذا التوصيل
- `InvalidState` - النزاع ليس في حالة `Open`

**الأحداث:** `dispute_resolved_payout`

**تغييرات الحالة:**
- ضبط `DisputeCase.status` إلى `ResolvedPayout`
- استدعاء `escrow_contract.resolve_dispute` بـ `release_to_driver = true`
- استدعاء `identity_reputation_contract.award_reputation` بالمكافأة المُهيَّأة
  من `get_dispute_reputation_reward()` (الافتراضي 5 نقاط، إن كان مُهيَّأ)

**مثال:**
```rust
dispute_contract.resolve_dispute_pay_driver(&admin, &delivery_id);
```

#### `resolve_dispute_split_funds`
حكم المسؤول: تقسيم أموال الضمان بين المُرسِل والسائق.

**المعاملات:**
- `caller: Address` - عنوان المسؤول
- `delivery_id: DeliveryId` - معرّف التوصيل
- `sender_share_bps: u32` - حصة المُرسِل من الضمان بنقاط الأساس (0–10,000)

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس مسؤولًا
- `DeliveryNotFound` - لا يوجد نزاع لهذا التوصيل
- `InvalidState` - النزاع ليس في حالة `Open`

**الأحداث:** `dispute_resolved_split`

**تغييرات الحالة:**
- ضبط `DisputeCase.status` إلى `Split`
- استدعاء `escrow_contract.resolve_dispute_split` بالتقسيم المحدَّد بنقاط الأساس
- استدعاء `identity_reputation_contract.decrease_reputation` بالعقوبة المُهيَّأة من `get_dispute_split_penalty()` (الافتراضي 5 نقاط، إن كان مُهيَّأ)

**مثال:**
```rust
dispute_contract.resolve_dispute_split_funds(
    &admin,
    &delivery_id,
    5000  // 50/50 split
);
```

#### `force_resolve_dispute`
يسمح لأي طرف في التوصيل بفرض تقسيم افتراضي 50/50 بعد انقضاء نافذة الحل
المُهيَّأة.

**المعاملات:**
- `caller: Address` - المُرسِل أو المستلِم أو السائق المُسنَد
- `delivery_id: DeliveryId` - معرّف التوصيل

**التفويض:** أي طرف في التوصيل؛ يجب أن يكون المستدعي هو المُرسِل أو المستلِم أو السائق المُسنَد.

**الأخطاء:**
- `DeliveryNotFound` - لا يوجد نزاع لهذا التوصيل
- `Unauthorized` - المستدعي ليس طرفًا في التوصيل
- `InvalidState` - النزاع ليس `Open`، أو لم تنقضِ بعد مهلة الحل

**الأحداث:** `dispute_force_resolved`

**تغييرات الحالة:**
- تحديد النزاع كـ `Split`
- تسجيل الطابع الزمني للحل القسري وحلّه
- استدعاء `escrow_contract.resolve_dispute_split` بتقسيم افتراضي 50/50 بين المُرسِل والسائق

**مثال:**
```rust
dispute_contract.force_resolve_dispute(&sender, &delivery_id);
```

---

## عقد إدارة الأسطول

يدير أساطيل السائقين — تسجيل الأسطول، وتهيئة الخزينة، ودعوات السائقين،
وتوجيه المدفوعات.

### الأنواع

#### `FleetId`
```rust
pub type FleetId = u64;
```

#### `DriverFleetStatus`
```rust
pub enum DriverFleetStatus {
    Pending,  // Driver invited but has not yet accepted
    Active,   // Driver accepted and is an active fleet member
    Removed,  // Driver was removed from the fleet history
}
```

#### `FleetProfile`
```rust
pub struct FleetProfile {
    pub fleet_id:             FleetId,
    pub owner:                Address,
    pub treasury:             Address,
    pub active:               bool,
    pub total_active_drivers: u32,
    pub signers:              Vec<Address>,
    pub signature_threshold:  u32,
}
```

### التهيئة

#### `init`
تهيئة عقد إدارة الأسطول.

**المعاملات:**
- `admin: Address` - مسؤول العقد

**التفويض:** ناشر العقد

**الأخطاء:**
- `AlreadyInitialized` - العقد مُهيَّأ بالفعل

**تغييرات الحالة:**
- ضبط مسؤول البروتوكول
- إعادة ضبط عدّاد الأسطول إلى `0`

#### `set_identity_contract`
اقتراح عقد الهوية/السمعة المُستخدَم لإنشاء ملف تعريف السائق تلقائيًا عند
تسجيل الأسطول. يبقى العنوان النشط دون تغيير حتى تنقضي فترة المراجعة ذات
الثلاثة أيام ويُستدعى `confirm_identity_contract`.

**المعاملات:**
- `admin: Address` - عنوان المسؤول
- `identity_contract: Address` - عنوان عقد سمعة الهوية

**التفويض:** المسؤول فقط

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ

**القيمة المعلَّقة:** `get_pending_identity_contract`

#### `confirm_identity_contract`
تطبيق عقد الهوية المعلَّق بعد فترة مراجعته ذات الثلاثة أيام.

**المعاملات:** لا شيء

**التفويض:** بلا إذن بعد وقت تفعيل الاقتراح

**الأخطاء:** `NoPendingContractChange`، `ContractChangeTimelockNotElapsed`

#### `set_escrow_contract`
اقتراح عقد الضمان المُستخدَم لفحوصات إيقاف الأسطول. يصبح نشطًا بعد ثلاثة
أيام واستدعاء منفصل لـ `confirm_escrow_contract`. العنوان المعلَّق متاح عبر
`get_pending_escrow_contract`.

#### `confirm_escrow_contract`
تطبيق عقد الضمان المعلَّق بعد فترة مراجعته ذات الثلاثة أيام.

**المعاملات:** لا شيء

**التفويض:** بلا إذن بعد وقت تفعيل الاقتراح

**الأخطاء:** `NoPendingContractChange`، `ContractChangeTimelockNotElapsed`

### عمليات الأسطول

#### `register_fleet`
تسجيل أسطول جديد، يُرجِع معرّف الأسطول المُسنَد إليه.

**المعاملات:**
- `owner: Address` - مالك الأسطول (يجب أن يوقِّع المعاملة)
- `treasury: Address` - المحفظة المستلِمة لمدفوعات السائقين لهذا الأسطول

**التفويض:** المالك (يجب أن يوقِّع)

**القيمة المُرجَعة:** `FleetId`

**الأخطاء:**
- `NotInitialized` - عدّاد الأسطول غير موجود (العقد لم يُهيَّأ)

**الأحداث:** `fleet_registered`

**تغييرات الحالة:**
- زيادة عدّاد الأسطول وحفظه
- إنشاء وتخزين `FleetProfile`
- استدعاء `identity_reputation_contract.register_driver` للمالك عندما يكون عقد هوية مُهيَّأ

#### `get_fleet`
استرجاع الملف التعريفي المخزَّن لأسطول.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول

**القيمة المُرجَعة:** `FleetProfile`

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف

#### `deactivate_fleet`
تعطيل أسطول نشط. هذه خطوة نهائية في دورة الحياة: تُرفَض الدعوات الجديدة
وتعود `get_payout_address` إلى عنوان السائق نفسه حتى يُعاد تفعيل الأسطول أو
استبداله.

**المعاملات:**
- `caller: Address` - مالك الأسطول أو مسؤول البروتوكول
- `fleet_id: FleetId` - معرّف الأسطول

**التفويض:** مالك الأسطول أو مسؤول العقد

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس مالك الأسطول ولا المسؤول

**الأحداث:** `fleet_deactivated`

#### `reactivate_fleet`
إعادة تفعيل أسطول أُوقِف سابقًا بـ `deactivate_fleet`، مما يُعيد دعوات
السائقين العادية والمدفوعات الموجَّهة عبر الخزينة. يُحاكي دورة حياة
`suspend_driver` / `reinstate_driver` المُستخدَمة في
identity_reputation_contract.

**المعاملات:**
- `caller: Address` - مالك الأسطول أو مسؤول البروتوكول
- `fleet_id: FleetId` - معرّف الأسطول

**التفويض:** مالك الأسطول أو مسؤول العقد

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس مالك الأسطول ولا المسؤول
- `InvalidConfiguration` - الأسطول نشط بالفعل

**الأحداث:** `fleet_reactivated`

**ملاحظات:**
- تُحفَظ قائمة السائقين وعدد `total_active_drivers` عبر التعطيل؛ إعادة
  التفعيل لا تستعيد السائقين المُزالين.
- وجهات الدفع للضمانات المُنشَأة أثناء تعطيل الأسطول غير متأثرة — تلك
  حُدِّدت وقت إنشاء الضمان.

#### `admin_reassign_fleet_owner`
اقتراح إعادة إسناد طارئة لمفتاح مالك أسطول مُخترَق. لا تدخل إعادة الإسناد
حيز التنفيذ حتى يقبلها العنوان المُقترَح بشكل منفصل.

**المعاملات:**
- `admin: Address` - مسؤول العقد
- `fleet_id: FleetId` - معرّف الأسطول
- `new_owner: Address` - المالك البديل

**التفويض:** مسؤول البروتوكول فقط

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس المسؤول

**تغييرات الحالة:**
- تخزين المالك الجديد المعلَّق دون تغيير الملف التعريفي للأسطول.
- إعادة الاقتراح تستبدل الهدف المعلَّق.

**الأحداث:** `fleet_owner_reassignment_proposed`

#### `accept_fleet_owner_reassignment`
قبول إعادة إسناد مالك مُقترَحة من المسؤول ومعلَّقة. يجوز القبول فقط
للعنوان المُقترَح بالضبط، ويجب أن يُخوِّل الاستدعاء.

**المعاملات:**
- `new_owner: Address` - المالك الجديد المُقترَح (يجب أن يوقِّع)
- `fleet_id: FleetId` - معرّف الأسطول

**تغييرات الحالة:**
- تحديث `profile.owner` إلى `new_owner`
- إعادة ضبط `profile.signers` إلى `[new_owner]` مع `signature_threshold = 1`
- مسح أي تحديث خزينة معلَّق من المالك السابق
- إزالة إعادة الإسناد المعلَّقة

**الأحداث:** `fleet_owner_reassigned`

#### `admin_force_update_treasury`
تجاوز طارئ يستبدل خزينة الأسطول دون انتظار المهلة الزمنية الخاصة بالمالك.
يتجاوز هذا التدفق العادي لتغيير الخزينة من قِبل المالك ويمسح أي تحديث معلَّق
من جانب المالك بحيث لا يستطيع استبدال العنوان الطارئ لاحقًا.

**المعاملات:**
- `admin: Address` - مسؤول العقد
- `fleet_id: FleetId` - معرّف الأسطول
- `new_treasury: Address` - عنوان الخزينة البديل

**التفويض:** مسؤول البروتوكول فقط

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس المسؤول

**الأحداث:** `fleet_treasury_force_updated`

#### `update_fleet_treasury`
اقتراح محفظة خزينة جديدة لأسطول قائم. لا يدخل هذا حيز التنفيذ فورًا؛ يصبح
التغيير مؤهَّلًا فقط بعد انقضاء `TREASURY_CHANGE_TIMELOCK_SECONDS` (3 أيام).

**المعاملات:**
- `owner: Address` - مالك الأسطول (يجب أن يوقِّع)
- `fleet_id: FleetId` - معرّف الأسطول
- `treasury: Address` - عنوان محفظة الخزينة الجديد المُقترَح

**التفويض:** مالك الأسطول

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس مالك الأسطول

**الأحداث:** `fleet_treasury_change_proposed`

#### `confirm_fleet_treasury_update`
تطبيق تغيير خزينة مُقترَح سابقًا بعد انقضاء مهلته الزمنية.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول

**الأخطاء:**
- `NoPendingTreasuryChange` - لم يُقترَح أي تغيير خزينة لهذا الأسطول
- `TimelockNotElapsed` - لم تنقضِ بعد مهلة الاقتراح الزمنية
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `FleetInactive` - عُطِّل الأسطول منذ اقتراح التغيير؛ تبقى التهيئة الأساسية
  للأسطول المُعطَّل مجمَّدة (المشكلة #467)

**الأحداث:** `fleet_treasury_updated`

#### `get_pending_treasury_update`
إرجاع تغيير الخزينة المعلَّق لأسطول، إن وُجد.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول

**القيمة المُرجَعة:** `Option<PendingTreasuryChange>`

### إدارة السائقين

#### `add_driver_to_fleet`
دعوة سائق للانضمام إلى أسطول.

**المعاملات:**
- `caller: Address` - موقِّع مخوَّل أو المالك
- `fleet_id: FleetId` - معرّف الأسطول
- `driver: Address` - السائق المراد دعوته

**التفويض:** موقِّع مخوَّل وفق قاعدة التوقيع المُهيَّأة للأسطول

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `FleetInactive` - عُطِّل الأسطول
- `Unauthorized` - المستدعي ليس موقِّعًا مخوَّلًا
- `DriverAlreadyInvited` - توجد دعوة معلَّقة بالفعل لهذا السائق
- `DriverAlreadyActive` - السائق عضو نشط بالفعل

**الأحداث:** `driver_invited`

**تغييرات الحالة:**
- تخزين `DriverFleetStatus::Pending` لـ `(fleet_id, driver)`

#### `cancel_invite`
إلغاء دعوة سائق معلَّقة قبل قبولها.

**المعاملات:**
- `owner: Address` - موقِّع مخوَّل للأسطول
- `fleet_id: FleetId` - معرّف الأسطول
- `driver: Address` - السائق الذي تُسحَب دعوته

**التفويض:** موقِّع مخوَّل للأسطول

**السلوك:** ينقل سجل الدعوة إلى الحالة النهائية `Removed` (يُحفَظ السجل، لا
يُحذَف) ويمدِّد مدة بقائه (TTL)، بما يتوافق مع
`remove_driver_from_fleet`. يمكن إعادة دعوة سائق أُلغيت دعوته سابقًا.

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `InviteNotFound` - لا توجد دعوة معلَّقة لهذا السائق
- `DriverAlreadyActive` - السائق نشط بالفعل في الأسطول

#### `accept_fleet_invite`
قبول دعوة أسطول معلَّقة.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول
- `driver: Address` - السائق الذي يقبل الدعوة (يجب أن يوقِّع)

**التفويض:** السائق (يجب أن يوقِّع)

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `FleetInactive` - عُطِّل الأسطول منذ إصدار الدعوة
- `InviteNotFound` - لا توجد دعوة معلَّقة لهذا السائق
- `DriverAlreadyActive` - السائق عضو نشط بالفعل
- `RosterFull` - الأسطول يحمل بالفعل `MAX_ROSTER_SIZE` من السائقين النشطين
- `DriverNotRegistered` - العنوان القابِل لا يملك `DriverProfile` في عقد
  الهوية/السمعة المُهيَّأ، لذا ما كان ليستطيع قانونيًا إتمام توصيل أبدًا
  (المشكلة #451). **يُتخطَّى التحقق بالكامل عندما لا يكون أي عقد هوية
  مُهيَّأ.**

**الأحداث:** `invite_accepted`

**تغييرات الحالة:**
- ضبط `DriverFleetStatus::Active` لـ `(fleet_id, driver)`
- زيادة `FleetProfile.total_active_drivers`
- إلحاق السائق كإدخال مفهرَس في القائمة

#### `remove_driver_from_fleet`
إزالة سائق من أسطول. يمكن لموقِّع على الأسطول أو للسائق نفسه بدء الإزالة.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول
- `caller: Address` - موقِّع الأسطول أو السائق الذي تجري إزالته (يجب أن يوقِّع)
- `driver: Address` - السائق المراد إزالته

**التفويض:** موقِّع الأسطول أو السائق نفسه

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس موقِّعًا مخوَّلًا ولا السائق
- `InviteNotFound` - لا يوجد سجل أسطول لهذا السائق

**الأحداث:** `driver_removed`

**تغييرات الحالة:**
- ضبط حالة عضوية السائق إلى `Removed`
- تقليل `FleetProfile.total_active_drivers` إذا كان السائق نشطًا
- ضغط فهرس القائمة بحيث يبقى متجاورًا

#### `get_driver_fleet_status`
إرجاع حالة عضوية سائق في أسطول، أو `None` إذا لم يوجد سجل.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `Option<DriverFleetStatus>`

#### `get_fleet_roster`
إرجاع صفحة من قائمة السائقين النشطين لأسطول.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول
- `offset: u32` - فهرس القائمة الذي يبدأ منه القراءة
- `limit: u32` - أقصى عدد إدخالات يُرجَع، محدود بـ `MAX_ROSTER_PAGE_SIZE` (100)

**القيمة المُرجَعة:** `Vec<Address>` — الصفحة المطلوبة، محدودة بعدد السائقين النشطين الفعلي للأسطول

**ملاحظات:** تُخزَّن القائمة كإدخالات مفهرَسة فرديًا، لذا فإن التعداد غير
المحدود سيتجاوز حدود مُدخلات القراءة لدفتر الأستاذ في Soroban بالنسبة
للأساطيل الكبيرة (المشكلة #442). كرِّر `offset` بخطوات بحجم `limit` لتصفُّح
القائمة الكاملة.

#### `configure_signers`
تهيئة مجموعة الموقِّعين وحد التوقيع لأسطول.

**المعاملات:**
- `owner: Address` - مالك الأسطول
- `fleet_id: FleetId` - معرّف الأسطول
- `signers: Vec<Address>` - عناوين الموقِّعين المخوَّلين
- `threshold: u32` - الحد الأدنى من التوقيعات المطلوبة لتنفيذ الإجراءات المقيَّدة بالموقِّعين

**التفويض:** مالك الأسطول فقط

**الأخطاء:**
- `FleetNotFound` - لا يوجد أسطول بهذا المعرّف
- `Unauthorized` - المستدعي ليس مالك الأسطول
- `InvalidConfiguration` - الحد صفر أو يتجاوز حجم مجموعة الموقِّعين، أو مجموعة الموقِّعين تتجاوز `MAX_SIGNERS_PER_FLEET` (20)

**الأحداث:** `signers_configured`

#### `get_fleet_signers`
إرجاع الموقِّعين المُهيَّأين والحد لأسطول.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول

**القيمة المُرجَعة:** `(Vec<Address>, u32)`

### توجيه المدفوعات

#### `get_payout_address`
إرجاع العنوان الذي ينبغي لعقد الضمان توجيه الأموال إليه لسائق وأسطول معيّنَين.

**المعاملات:**
- `driver: Address` - عنوان السائق
- `fleet_id: FleetId` - معرّف الأسطول

**القيمة المُرجَعة:** `Address` — خزينة الأسطول إذا كان السائق عضوًا نشطًا؛ وإلا عنوان السائق نفسه

---

## عقد سمعة الهوية

يدير ملفات تعريف السائقين والمستخدمين على السلسلة، وحالة KYC، وتقييم السمعة.

### الأنواع

#### `UserProfile`
مُعرَّف مرة واحدة في `shared_types` ومستورَد هنا (دون إعادة تعريف محلي).
```rust
pub struct UserProfile {
    pub address:       Address,
    pub registered_at: u64,
}
```

#### `DriverProfile`
مُعرَّف مرة واحدة في `shared_types` ومستورَد هنا (دون إعادة تعريف محلي).
```rust
pub struct DriverProfile {
    pub address:               Address,
    pub deliveries_completed:  u32,
    pub reputation_score:      u32,   // 0–100
    pub registered_at:         u64,
    pub kyc_verified:          bool,
    pub status:                DriverStatus,
}
```

#### `DriverStatus`
```rust
pub enum DriverStatus {
    Active,     // Registered and eligible to participate
    Suspended,  // Administratively suspended; profile preserved for audit
}
```

#### `DriverTier`
```rust
pub enum DriverTier {
    Bronze,  // score < 50
    Silver,  // 50 ≤ score < 75
    Gold,    // score ≥ 75
}
```

### التهيئة

#### `init`
تهيئة العقد بعنوان مسؤول فقط.

**المعاملات:**
- `admin: Address` - مسؤول العقد

**التفويض:** ناشر العقد

**الأخطاء:**
- `AlreadyInitialized` - العقد مُهيَّأ بالفعل

#### `initialize`
تهيئة العقد بعنوان مسؤول وعناوين عقود نظيرة (التوصيل والنزاع).

**المعاملات:**
- `admin: Address` - مسؤول العقد (يجب أن يوقِّع)
- `delivery_contract: Address` - عنوان عقد التوصيل
- `dispute_contract: Address` - عنوان عقد حل النزاعات

**التفويض:** المسؤول (يجب أن يوقِّع)

**الأخطاء:**
- `AlreadyInitialized` - العقد مُهيَّأ بالفعل

### عمليات المسؤول

#### `get_admin`
إرجاع عنوان المسؤول الحالي.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ

#### `set_reputation_config`
ضبط إعدادات التقييم لمكافآت السمعة المبنية على إتمام التوصيل.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `config: ReputationConfig` - إعداد المكافآت الجديد

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ

**الأحداث:** `reputation_config_updated` - `(admin, config)`

**الافتراضيات:**
- `base_points = 5`
- `heavy_cargo_points = 3`
- `fragile_points = 2`

#### `get_reputation_config`
إرجاع هيكل مكافآت السمعة المُهيَّأ.

**القيمة المُرجَعة:** `ReputationConfig`

#### `set_delivery_contract`
اقتراح عنوان عقد التوصيل المسموح له باستدعاء تحديثات السمعة. يتغيَّر العنوان
النشط فقط بعد ثلاثة أيام واستدعاء منفصل لـ `confirm_delivery_contract`.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `delivery_contract: Address` - عنوان عقد التوصيل

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ

**الأحداث:** `delivery_contract_change_proposed`؛ يُصدِر التأكيد
`delivery_contract_updated` - `(admin, delivery_contract)`

#### `confirm_delivery_contract`
تطبيق عقد التوصيل المعلَّق بعد فترة مراجعته ذات الثلاثة أيام.

**المعاملات:** لا شيء

**التفويض:** بلا إذن بعد وقت تفعيل الاقتراح

#### `set_dispute_contract`
ضبط عنوان عقد حل النزاعات المخوَّل بتفويض تغييرات السمعة.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `dispute_contract: Address` - عنوان عقد حل النزاعات

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ

**الأحداث:** `dispute_contract_updated` - `(admin, dispute_contract)`

#### `get_delivery_contract`
إرجاع عنوان عقد التوصيل المُهيَّأ.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ

#### `get_dispute_contract`
إرجاع عنوان عقد النزاع المُهيَّأ.

**القيمة المُرجَعة:** `Address`

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ

#### `set_authorized_contract`
منح أو إلغاء تفويض الاستدعاء عبر العقود.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `contract_addr: Address` - العقد المراد تفويضه أو إلغاء تفويضه
- `authorized: bool` - `true` للمنح، `false` للإلغاء

**التفويض:** المسؤول فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ

**الأحداث:** `authorized_contract_updated` - `(admin, contract_addr, authorized)`

#### `is_authorized_contract`
التحقق مما إذا كان عنوان عقد مخوَّلًا لإجراء استدعاءات عبر العقود.

**المعاملات:**
- `contract_addr: Address` - عنوان العقد المراد فحصه

**القيمة المُرجَعة:** `bool`

#### `update_driver_kyc_status`
تحديث حالة التحقق من KYC لسائق.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `driver: Address` - السائق الذي يجري تحديث حالة KYC الخاصة به
- `kyc_verified: bool` - حالة التحقق من KYC الجديدة

**التفويض:** المسؤول فقط

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ
- `ProviderNotFound` - ملف تعريف السائق غير موجود

**الأحداث:** `kyc_status_updated`

**مثال:**
```rust
identity_contract.update_driver_kyc_status(&admin, &driver, &true);
```

#### `suspend_driver`
تعليق سائق مُسجَّل. يضبط `DriverProfile.status` إلى `DriverStatus::Suspended`.

**لا يُحذَف سجل الملف التعريفي أبدًا** — يُحفَظ كل التاريخ (درجة السمعة،
التوصيلات المُتمَّة، حالة KYC). يمنع هذا سائقًا معلَّقًا من استدعاء
`register_driver` مجددًا للحصول على صفحة بيضاء، لأن تلك الدالة متكرِّرة
(idempotent) وتُرجِع الملف التعريفي القائم دون تغيير.

> **ملاحظة:** جعل `assign_driver` مشروطًا بحالة تعليق السائق مهمة متابعة
> مقصودة في `delivery_contract` وخارج نطاق هذا الملف.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `driver: Address` - السائق المراد تعليقه

**التفويض:** المسؤول فقط

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ
- `ProviderNotFound` - ملف تعريف السائق غير موجود
- `InvalidState` - السائق معلَّق بالفعل

**الأحداث:** `driver_suspended`

**تغييرات الحالة:**
- ضبط `DriverProfile.status` إلى `DriverStatus::Suspended`
- بقية حقول الملف التعريفي دون تغيير

**مثال:**
```rust
identity_contract.suspend_driver(&admin, &driver);
```

#### `reinstate_driver`
إعادة سائق معلَّق سابقًا إلى الخدمة. يضبط `DriverProfile.status` مرة أخرى
إلى `DriverStatus::Active`. يُحتفَظ بكل السمعة والتاريخ المتراكمَين.

**المعاملات:**
- `admin: Address` - عنوان المسؤول (يجب أن يوقِّع)
- `driver: Address` - السائق المراد إعادته

**التفويض:** المسؤول فقط

**الأخطاء:**
- `NotInitialized` - العقد لم يُهيَّأ
- `Unauthorized` - المستدعي ليس المسؤول المحفوظ
- `ProviderNotFound` - ملف تعريف السائق غير موجود
- `InvalidState` - السائق نشط بالفعل (غير معلَّق)

**الأحداث:** `driver_reinstated`

**تغييرات الحالة:**
- ضبط `DriverProfile.status` إلى `DriverStatus::Active`

**مثال:**
```rust
identity_contract.reinstate_driver(&admin, &driver);
```

#### `is_driver_suspended`
التحقق مما إذا كان ملف تعريف سائق معلَّقًا حاليًا.

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `bool` — `true` إذا كان الملف موجودًا ويحمل `DriverStatus::Suspended`، و`false` خلاف ذلك

**مثال:**
```rust
let suspended: bool = identity_contract.is_driver_suspended(&driver);
```

### إدارة الملفات التعريفية

#### `register_driver`
تسجيل ملف تعريف سائق جديد بدرجة سمعة ابتدائية تبلغ 50. متكرِّر (idempotent):
إذا كان ملف تعريف موجودًا بالفعل لهذا العنوان، يُرجَع الملف القائم دون
تغيير (دون حدث، ودون تعديل حالة)، على غرار `register_user`. هذا يعني أن
سائقًا معلَّقًا لا يستطيع إعادة ضبط درجته بإعادة التسجيل، ولا يحتاج
المستدعون عبر العقود إلى فحوصات دفاعية مسبقة لتجنب خطأ `AlreadyInitialized`.

**المعاملات:**
- `driver: Address` - عنوان السائق (يجب أن يوقِّع)

**التفويض:** السائق (يجب أن يوقِّع)

**القيمة المُرجَعة:** `DriverProfile` — الملف التعريفي المُنشَأ حديثًا، أو الملف القائم

**الأحداث:** `driver_registered` (التسجيل الأول فقط)

**تغييرات الحالة:**
- إنشاء `DriverProfile` بـ `reputation_score = 50` و `deliveries_completed = 0` و `kyc_verified = false`

**مثال:**
```rust
identity_contract.register_driver(&driver);
```

#### `register_user`
تسجيل ملف تعريف مستخدم جديد (مُرسِل/مستلِم). متكرِّر: إذا كان ملف تعريف
موجودًا بالفعل لهذا العنوان، يُرجَع الملف القائم دون تغيير.

**المعاملات:**
- `user: Address` - عنوان المستخدم (يجب أن يوقِّع)

**التفويض:** المستخدم (يجب أن يوقِّع)

**القيمة المُرجَعة:** `UserProfile` — الملف التعريفي المُنشَأ حديثًا، أو الملف القائم

**الأحداث:** `user_registered` (التسجيل الأول فقط)

#### `get_driver_profile`
استرجاع ملف تعريف سائق.

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `DriverProfile`

**الأخطاء:**
- `ProviderNotFound` - ملف تعريف السائق غير موجود

#### `get_user_profile`
استرجاع ملف تعريف مستخدم.

**المعاملات:**
- `user: Address` - عنوان المستخدم

**القيمة المُرجَعة:** `UserProfile`

**الأخطاء:**
- `ProviderNotFound` - ملف تعريف المستخدم غير موجود

#### `has_user_profile`
التحقق مما إذا كان ملف تعريف مستخدم موجودًا.

**المعاملات:**
- `user: Address` - عنوان المستخدم

**القيمة المُرجَعة:** `bool`

#### `has_driver_profile`
التحقق مما إذا كان ملف تعريف سائق موجودًا بالفعل.

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `bool`

### إدارة السمعة

#### `increase_reputation`
زيادة درجة سمعة سائق بعد نجاح توصيل.

**المعاملات:**
- `caller: Address` - يجب أن يكون عقد التوصيل أو عقد النزاع
- `driver: Address` - السائق الذي يجري تحديث درجته
- `delivery_id: u64` - معرّف التوصيل (لإصدار الحدث)
- `weight_grams: u32` - وزن البضاعة بالغرام (أكثر من 5,000 غرام يضيف نقاط إضافية)
- `fragile: bool` - ما إذا كانت البضاعة قابلة للكسر (تضيف نقاطًا إضافية)

**التفويض:** عقد التوصيل أو عقد النزاع فقط

**الأخطاء:**
- `NotInitialized` - عناوين العقود غير مُهيَّأة
- `Unauthorized` - المستدعي ليس عقدًا مخوَّلًا
- `ProviderNotFound` - ملف تعريف السائق غير موجود
- `InvalidState` - السائق معلَّق (السمعة مجمَّدة حتى إعادته إلى الخدمة)

**الأحداث:** `reputation_increased`

**تغييرات الحالة:**
- إضافة 5 نقاط أساسية + 3 نقاط للبضاعة الثقيلة (أكثر من 5,000 غرام) + 2 نقطة للبضاعة القابلة للكسر
- تحديد `reputation_score` عند 100 كحد أقصى
- زيادة `deliveries_completed`
- يُرفَض بـ `InvalidState` بينما السائق معلَّق

**مثال:**
```rust
identity_contract.increase_reputation(
    &delivery_contract,
    &driver,
    1u64,      // delivery_id
    6000u32,   // weight_grams (adds bonus)
    true       // fragile (adds bonus)
);
```

#### `decrease_reputation`
تقليل درجة سمعة سائق عقب حل نزاع لصالح المُرسِل.

**المعاملات:**
- `caller: Address` - يجب أن يكون عقد التوصيل أو عقد النزاع
- `driver: Address` - السائق الذي تُعاقَب درجته
- `points: u32` - عدد نقاط السمعة المراد خصمها

**التفويض:** عقد التوصيل أو عقد النزاع فقط

**الأخطاء:**
- `NotInitialized` - عناوين العقود غير مُهيَّأة
- `Unauthorized` - المستدعي ليس عقدًا مخوَّلًا
- `ProviderNotFound` - ملف تعريف السائق غير موجود

**الأحداث:** `reputation_decreased`

**تغييرات الحالة:**
- تقليل `reputation_score` بمقدار `points`، مع توقف عند الصفر (طرح مُشبِع)
- غير مرتبطة عمدًا بتعليق السائق — يجب أن تصل العقوبات حتى أثناء تعليق
  السائق (فقط *زيادات* السمعة تتجمَّد عند التعليق)

**مثال:**
```rust
identity_contract.decrease_reputation(
    &dispute_contract,
    &driver,
    10u32  // deduct 10 points
);
```

#### `award_reputation`
إضافة رصيد سمعة ثابت لسائق — يُستخدَم عندما يُحل نزاع لصالح السائق. على عكس
`increase_reputation`، لا تشتق هذه الدالة النقاط من صفات البضاعة **ولا**
تزيد `deliveries_completed` (حكم النزاع ليس إتمام توصيل، وعدّه كذلك سيُحدِث
عدًّا مزدوجًا إذا تم تأكيد التوصيل لاحقًا).

**المعاملات:**
- `caller: Address` - يجب أن يكون عقد التوصيل أو عقد النزاع
- `driver: Address` - السائق الذي تُضاف إلى رصيده النقاط
- `points: u32` - عدد نقاط السمعة المراد إضافتها

**التفويض:** عقد التوصيل أو عقد النزاع فقط

**الأخطاء:**
- `Unauthorized` - المستدعي ليس عقدًا مخوَّلًا
- `ProviderNotFound` - ملف تعريف السائق غير موجود
- `InvalidState` - السائق معلَّق (السمعة مجمَّدة حتى إعادته إلى الخدمة)

**الأحداث:** `reputation_awarded`

**تغييرات الحالة:**
- زيادة `reputation_score` بمقدار `points`، محدودة عند 100
- `deliveries_completed` دون تغيير
- يُرفَض بـ `InvalidState` بينما السائق معلَّق

**مثال:**
```rust
identity_contract.award_reputation(
    &dispute_contract,
    &driver,
    5u32  // flat dispute reward
);
```

### الدرجة والأهلية

#### `get_driver_tier`
إرجاع درجة السائق الحالية بناءً على درجة سمعته.

| نطاق الدرجة | المستوى |
|-------------|--------|
| 0 – 49      | برونزي |
| 50 – 74     | فضي |
| 75 – 100    | ذهبي |

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `DriverTier`

**الأخطاء:**
- `ProviderNotFound` - ملف تعريف السائق غير موجود

#### `is_eligible_for_enterprise`
التحقق مما إذا كانت درجة سمعة سائق تبلغ حد المؤسسات (≥ 75).

**المعاملات:**
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `bool`

**الأخطاء:**
- `ProviderNotFound` - ملف تعريف السائق غير موجود

---

## عقد التسوية

يدير مبادلات العملات عبر الحدود أثناء الإفراج عن الضمان، مما يسمح للسائقين
باستلام الدفع بالأصل المفضَّل لديهم عبر موجِّه مبادلة (swap router) مُهيَّأ من
المسؤول. يجب أن يُنفِّذ الموجِّه المُهيَّأ `swap_exact_tokens_for_tokens` بمعاملات
`(caller, from_token, to_token, recipient, amount, min_amount_out)` ويُرجِع
`amount_out` الفعلي. يجب أن يستهلك مبلغ المصدر المعتمَد ويُسلِّم المخرجات
مباشرةً إلى `recipient`. يموِّل الضمان عقد التسوية مباشرة قبل استدعاء
المبادلة. يجب أن تُنفَّذ المبادلات قبل الموعد النهائي المُقدَّم، والذي يُحَد
بـ300 ثانية بعد الطابع الزمني الحالي لدفتر الأستاذ.

### التهيئة

#### `init`
تهيئة عقد التسوية.

**المعاملات:**
- `admin: Address` - مسؤول العقد (يجب أن يوقِّع)

**التفويض:** المسؤول (يجب أن يوقِّع)

### دوال الاستعلام

#### `set_swap_router`
تهيئة موجِّه المبادلة الموثوق.

**المعاملات:**
- `admin: Address` - مسؤول العقد (يجب أن يوقِّع)
- `router: Address` - الموجِّه الذي يُنفِّذ واجهة المبادلة الموصوفة أعلاه

**التفويض:** المسؤول (يجب أن يوقِّع)

#### `get_swap_router`
إرجاع موجِّه المبادلة المُهيَّأ، إن ضُبِط أحدها.

**القيمة المُرجَعة:** `Option<Address>`

#### `get_driver_preference`
إرجاع الأصل المفضَّل للدفع للسائق، إن ضُبِط أحدها.

**المعاملات:**
- `_driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `Option<Address>`

### عمليات التسوية

#### `execute_settlement_swap`
تنفيذ مبادلة أصول وتحويل المخرجات إلى مستلِم.

مصمَّمة للتكامل مع بورصة Stellar اللامركزية (DEX) أو مجمَّع سيولة لتحويل
`from_token` إلى `to_token` قبل قيد `recipient` بما لا يقل عن
`min_amount_out`.

**المعاملات:**
- `caller: Address` - المستدعي المخوَّل (يجب أن يوقِّع)
- `from_token: Address` - عنوان عقد الرمز المصدر
- `to_token: Address` - عنوان عقد الرمز الهدف
- `recipient: Address` - العنوان المستلِم للأموال المُبادَلة
- `amount: i128` - مبلغ `from_token` المراد مبادلته
- `min_amount_out: i128` - الحد الأدنى المقبول للمخرجات (حارس الانزلاق السعري)
- `deadline: u64` - طابع زمني Unix يُرفَض بعده يجب رفض المبادلة؛ يجب ألا
  يتجاوز 300 ثانية بعد الطابع الزمني الحالي لدفتر الأستاذ

**التفويض:** المستدعي (يجب أن يوقِّع)

**الأخطاء:**
- `SwapRouterNotConfigured` - لم يُهيَّأ أي موجِّه.
- `InvalidSwapParameters` - المبلغ، أو زوج الرموز، أو الحد الأدنى للمخرجات غير صالح.
- `InsufficientSwapBalance` - التسوية لا تحمل مبلغ الإدخال المطلوب.
- `SwapOutputBelowMinimum` - مخرجات الموجِّه أقل من `min_amount_out`.
- `SwapInputNotConsumed` - الموجِّه لم يستهلك مبلغ الإدخال المعتمَد بالضبط.
- `InvalidSwapDeadline` - الموعد النهائي منتهٍ أو يتجاوز نافذة الـ300 ثانية.

**القيمة المُرجَعة:** `()`

#### `get_driver_fleet_status`
الحصول على حالة السائق في أسطول.

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول
- `driver: Address` - عنوان السائق

**القيمة المُرجَعة:** `Option<DriverFleetStatus>` — Pending أو Active أو None

### التعداد

#### `get_fleet_roster`
الحصول على صفحة من السائقين في أسطول (المعلَّقين والنشطين معًا).

**المعاملات:**
- `fleet_id: FleetId` - معرّف الأسطول
- `offset: u32` - فهرس القائمة الذي يبدأ منه القراءة
- `limit: u32` - أقصى عدد إدخالات يُرجَع، محدود بـ `MAX_ROSTER_PAGE_SIZE` (100)

**القيمة المُرجَعة:** `Vec<Address>` — قائمة عناوين السائقين للصفحة المطلوبة

---

## الأنواع المشتركة

### التعدادات (Enums)

#### `DeliveryStatus`
```rust
pub enum DeliveryStatus {
    Pending,    // Created, awaiting driver
    Active,     // Driver assigned
    InTransit,  // Driver confirmed pickup
    Delivered,  // Recipient confirmed
    Disputed,   // Under dispute resolution
    Cancelled,  // Cancelled by sender
    Resolved,   // Dispute outcome applied to escrow
}
```

**الانتقالات الصالحة:**
- Pending → Active, Cancelled
- Active → InTransit, Disputed, Cancelled
- InTransit → Delivered, Disputed, Cancelled
- Delivered → Disputed
- Disputed → Delivered (عبر حل النزاع)، Resolved (عبر استرداد أو دفع أو تقسيم)
- Cancelled، Resolved → (حالات نهائية)

#### `EscrowState`
```rust
pub enum EscrowState {
    Locked,    // Funds secured, awaiting release/refund
    Released,  // Funds paid to driver
    Refunded,  // Funds returned to sender
    Paused,    // Frozen due to dispute
}
```

#### `CargoCategory`
```rust
pub enum CargoCategory {
    Documents,
    Electronics,
    Perishables,
    Clothing,
    General,
}
```

### الهياكل (Structs)

#### `DeliveryRecord`
```rust
pub struct DeliveryRecord {
    pub delivery_id: DeliveryId,
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>,
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub delivered_at: Option<u64>,
    pub transit_started_at: Option<u64>,
}
```

#### `EscrowRecord`
```rust
pub struct EscrowRecord {
    pub sender: Address,
    pub recipient: Address,
    pub driver: Address,
    pub token: Address,
    pub amount: i128,
    pub status: EscrowState,
    pub created_at: u64,
    pub disputed_by: Option<Address>,
    pub disputed_at: Option<u64>,
}
```

#### `DeliveryMetadata`
```rust
pub struct DeliveryMetadata {
    pub delivery_id: u64,
    pub origin: String,
    pub destination: String,
    pub cargo_description: CargoDescriptor,
    pub created_at: u64,
    pub estimated_delivery: u64,
}
```

#### `CargoDescriptor`
```rust
pub struct CargoDescriptor {
    pub weight_grams: u32,
    pub category: CargoCategory,
    pub fragile: bool,
}
```

تقبل `CargoDescriptor::has_valid_weight()` أوزانًا شاملة من غرام واحد حتى
1,000,000 غرام (1,000 كيلوغرام)؛ يستخدم التحقق من البيانات الوصفية للتوصيل
نفس الدالة.

#### `DriverProfile`
```rust
pub struct DriverProfile {
    pub address: Address,
    pub deliveries_completed: u32,
    pub reputation_score: u32,
    pub registered_at: u64,
    pub kyc_verified: bool,
    pub status: DriverStatus,       // Active or Suspended
}
```

### الأخطاء

#### `FaniLabError`
```rust
pub enum FaniLabError {
    Unauthorized = 1,           // Not authorized for this operation
    AlreadyInitialized = 2,     // Contract already initialized
    NotInitialized = 3,         // Contract not initialized
    DeliveryNotFound = 4,       // Invalid delivery ID
    InvalidState = 5,           // Invalid state transition
    InsufficientFunds = 6,      // Balance too low
    DuplicateDelivery = 8,      // Delivery ID exists
    ProviderNotFound = 9,       // Driver not found
    ProtocolPaused = 11,        // Protocol paused, fund movements halted
    LimitExceeded = 12,         // A bounded collection is already at its max length
    TimelockNotElapsed = 13,    // A timelocked operation was attempted too early
}
```

### الأحداث

جميع الأحداث مُعرَّفة في `shared_types::events`:

- `delivery_created` - إنشاء توصيل جديد
- `escrow_funded` - قفل الأموال في الضمان
- `driver_assigned` - إسناد سائق إلى توصيل
- `delivery_confirmed` - تأكيد المستلِم للتوصيل
- `escrow_released` - الإفراج عن الأموال للسائق
- `delivery_disputed` - رفع نزاع
- `escrow_refunded` - إعادة الأموال إلى المُرسِل
- `dispute_resolved` - حل النزاع من قِبل المسؤول

---

## معالجة الأخطاء

تُرجِع جميع دوال العقد القادرة على الفشل أخطاء Soroban عبر الماكرو `panic_with_error!`.

**أفضل ممارسات معالجة الأخطاء:**
1. تحقَّق من رموز الحالة المُرجَعة
2. حلِّل مُميِّز الخطأ (discriminant) من كائن `Status`
3. طابِق قيم تعداد الخطأ
4. نفِّذ منطق إعادة المحاولة لإخفاقات الشبكة
5. سجِّل جميع الأخطاء لأغراض التصحيح

### رموز الأخطاء حسب العقد

يحمل خطأ Soroban الخام (`Error(Contract, #N)`) رمزًا رقميًا فقط — ويعتمد معنى
ذلك الرمز على أي عقد أطلقه. يُعرِّف كل عقد تعداد `#[contracterror]` الخاص به
بدءًا من `1`، لذا يعني نفس الرقم أشياء مختلفة في عقود مختلفة.

يوجد الجدول الكامل والموثوق لكل متغيّر خطأ في مساحة العمل — مُصنَّفًا حسب
العقد المُصدِر، بحيث يمكن لمتكامِل يتعامل مع أخطاء من سلسلة استدعاءات متعددة
العقود البحث عن أي زوج `(contract, code)` في مكان واحد — في
**[`docs/ar/ERROR_CODES.md`](./ERROR_CODES.md)**. ذلك الملف هو المصدر الموثوق
الوحيد؛ حدِّثه (لا هذا القسم) عند تغيير متغيّرات الأخطاء.

---

## حدود المعدَّل والقيود

### حدود Soroban
- الحجم الأقصى للعقد: 64 كيلوبايت (WASM)
- الحد الأقصى لتعليمات المعالج (CPU) لكل استدعاء: قابل للتهيئة
- الحد الأقصى للذاكرة: 40 ميغابايت
- الحد الأقصى لحجم مُدخل التخزين: 64 كيلوبايت
- الحد الأقصى لمُدخلات دفتر الأستاذ لكل استدعاء: 256

### قيود FaniLab
- رسم المنصة: 0% - 10% (10,000 نقطة أساس)
- معرّف التوصيل: u64 (18 كوينتليون كحد أقصى)
- حقول النصوص: محدودة بحجم مُدخل التخزين
- مدة البقاء (TTL): 518,400 دفتر أستاذ (~30 يومًا افتراضيًا)

---

## حزم تطوير البرمجيات (SDKs) ومكتبات العملاء

### JavaScript/TypeScript
```typescript
import { Contract, networks } from '@stellar/stellar-sdk';

const escrow = new Contract(escrowContractId);
await escrow.call('release_escrow', recipient, deliveryId);
```

### Rust
```rust
use escrow_contract::EscrowContractClient;

let client = EscrowContractClient::new(&env, &contract_id);
client.release_escrow(&recipient, &delivery_id);
```

---

**إصدار الواجهة البرمجية (API)**: 1.0.0
**آخر تحديث**: يناير 2026
**Soroban SDK**: 27.0.0
