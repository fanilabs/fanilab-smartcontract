# مرجع رموز الأخطاء

المرجع الأساسي والموثوق الوحيد لكل تعداد (enum) من نوع `#[contracterror]` في
مساحة عمل FaniLab. يشير قسم "رموز الأخطاء حسب العقد" في `docs/API.md` إلى هذا
الملف بدلاً من الاحتفاظ بنسخة ثانية — حدّث هذا الملف عند إضافة متغيّر خطأ (variant)
جديد أو حذفه أو إعادة ترقيمه، ليبقى كلا المستندين دقيقَين.

## لماذا يوجد هذا الملف

يحمل خطأ Soroban الخام رمزًا رقميًا فقط: `Error(Contract, #N)`. ويعتمد معنى هذا
الرقم كليًا على *أي عقد* أطلقه — إذ يُعرّف كل عقد تعداد `#[contracterror]` الخاص
به بدءًا من `1`، لذا يعني نفس الرمز أشياء مختلفة في عقود مختلفة. يحتاج أي طرف
متكامل (integrator) يتعامل مع أخطاء آتية من سلسلة استدعاءات متعددة العقود
(مثل `delivery_contract` الذي يستدعي `escrow_contract` الذي يستدعي
`identity_reputation_contract`) إلى معرفة تعداد أي عقد يجب أن يُستخدم في البحث
عن الرمز. يسرد هذا الملف كل تعداد في مساحة العمل بحيث يمكن حل أي زوج
`(contract, code)` في مكان واحد.

يوجد عقدان — `dispute_resolution_contract` و `identity_reputation_contract` —
لا يُعرّفان تعداد خطأ محليًا خاصًا بهما، ويُطلقان فقط `FaniLabError` المشترك
أدناه.

## `FaniLabError` — مشترك بين العقود الستة جميعًا (`shared_types`)

| الرمز | المتغيّر (Variant) | المعنى |
|------|---------|---------|
| 1 | `Unauthorized` | المستدعي غير مخوَّل لتنفيذ الإجراء المطلوب. |
| 2 | `AlreadyInitialized` | حالة العقد أو البروتوكول مهيَّأة بالفعل. |
| 3 | `NotInitialized` | حالة العقد أو البروتوكول لم تُهيَّأ بعد. |
| 4 | `DeliveryNotFound` | تعذّر العثور على سجل التوصيل أو إدخال الضمان (escrow) المرتبط به. |
| 5 | `InvalidState` | العملية المطلوبة غير صالحة لحالة البروتوكول الحالية. |
| 6 | `InsufficientFunds` | رصيد العقد منخفض جدًا لإتمام التحويل المطلوب. |
| 8 | `DuplicateDelivery` | معرّف التوصيل موجود بالفعل في مخزون البروتوكول. |
| 9 | `ProviderNotFound` | تعذّر العثور على سجل مزوّد الخدمة أو السائق. |
| 11 | `ProtocolPaused` | البروتوكول متوقف مؤقتًا وحركة الأموال معطَّلة. |
| 12 | `LimitExceeded` | العملية المطلوبة ستتجاوز حدًا ثابتًا للسعة/النمو (مثلًا، `dispute_resolution_contract::add_evidence_hash` بعد أن يكون الطرف المستدعي قد أرسل بالفعل الحد الأقصى المسموح له وهو 20 تجزئة أدلة لهذا النزاع — يُطبَّق الحد لكل طرف مُرسِل على حدة، بحيث تتراكم كحد أقصى `3 × 20` تجزئة عبر أطراف التوصيل الثلاثة). |
| 13 | `TimelockNotElapsed` | جرت محاولة تنفيذ عملية مؤقَّتة (timelocked) قبل انقضاء مهلتها. |

ملاحظة: الرمزان `7` و `10` فجوتان غير مستخدمتين عمدًا نتيجة إزالة متغيّرات
سابقة — إنهما غير محجوزَين لأي شيء ولا ينبغي افتراض أنهما يعنيان "لا يوجد خطأ."

## `EscrowError` — `escrow_contract`

| الرمز | المتغيّر (Variant) | المعنى |
|------|---------|---------|
| 5 | `InvalidFee` | رسم المنصة المطلوب يتجاوز الحد الأقصى المُهيَّأ. |
| 6 | `InvalidToken` | الرمز (token) لا يطابق الرمز المُهيَّأ في البروتوكول. |
| 7 | `InvalidAmount` | مبلغ الضمان ليس موجبًا. |
| 8 | `NoPendingSettlementChange` | استُدعيت `confirm_settlement_contract` دون وجود اقتراح معلَّق. |
| 10 | `InvalidDriver` | عنوان السائق يطابق عنوان المُرسِل أو المستلِم، وهو غير مسموح به عند إنشاء الضمان. |
| 11 | `InvalidParties` | المُرسِل والمستلِم هما نفس العنوان. |
| 12 | `BatchTooLarge` | قائمة `create_escrows_batch` تتجاوز `MAX_BATCH_SIZE` (100). |

الإخفاقات المشتركة مثل `InvalidState` و `DeliveryNotFound` و
`InsufficientFunds` و `DuplicateDelivery` و `TimelockNotElapsed` و
`Unauthorized` و `NotInitialized` و `ProtocolPaused` تستخدم `FaniLabError`.

## `DeliveryError` — `delivery_contract`

| الرمز | المتغيّر (Variant) | المعنى |
|------|---------|---------|
| 2 | `InvalidMetadata` | البيانات الوصفية للتوصيل فشلت في التحقق من الصحة (مثل حدود الموقع أو الوزن). |
| 3 | `BatchTooLarge` | قائمة `create_deliveries_batch` تتجاوز `MAX_BATCH_SIZE` (100). |
| 4 | `InvalidDriver` | عنوان السائق يطابق مُرسِل أو مستلِم التوصيل. |
| 5 | `InvalidParties` | المُرسِل والمستلِم هما نفس العنوان. |
| 6 | `EscrowNotLocked` | الضمان غير موجود أو غير مقفَل بينما يُشترط أن يكون ممولًا ومقفَلًا. |

الإخفاقات المشتركة مثل `InvalidState` و `Unauthorized` و `DeliveryNotFound` و
`NotInitialized` تستخدم `FaniLabError`.

## `FleetError` — `fleet_management_contract`

| الرمز | المتغيّر (Variant) | المعنى |
|------|---------|---------|
| 4 | `FleetNotFound` | لا يوجد أسطول لمعرّف الأسطول المحدَّد. |
| 5 | `DriverAlreadyInvited` | السائق لديه بالفعل دعوة معلَّقة لهذا الأسطول. |
| 6 | `InviteNotFound` | لا توجد دعوة معلَّقة لهذا الزوج (سائق/أسطول). |
| 7 | `DriverAlreadyActive` | السائق عضو نشط بالفعل في هذا الأسطول. |
| 8 | `NoPendingTreasuryChange` | استُدعيت `confirm_fleet_treasury_update` دون وجود اقتراح معلَّق. |
| 10 | `FleetInactive` | العملية المطلوبة غير صالحة لأن الأسطول قد عُطِّل. |
| 11 | `InvalidConfiguration` | تهيئة الموقّعين تحتوي على حدّ (threshold) غير صالح، أو أُعيد تفعيل أسطول بينما هو نشط بالفعل. |
| 12 | `InternalStorageError` | قراءة ضغط القائمة (roster compaction) وجدت فتحة تخزين كان يُفترض وجودها لكنها غائبة. |
| 13 | `DriverNotRegistered` | استُدعيت `accept_fleet_invite` من عنوان لا يملك `DriverProfile` في عقد الهوية/السمعة المُهيَّأ (المشكلة #451). |
| 14 | `RosterFull` | الأسطول يحمل بالفعل `MAX_ROSTER_SIZE` من السائقين النشطين. |

الإخفاقات المشتركة مثل `AlreadyInitialized` و `NotInitialized` و
`Unauthorized` و `TimelockNotElapsed` تستخدم `FaniLabError`.

## `SettlementError` — `settlement_contract`

| الرمز | المتغيّر (Variant) | المعنى |
|------|---------|---------|
| 1 | `SwapNotImplemented` | خطأ قديم؛ عمليات مبادلة التسوية تُوجَّه الآن عبر موجِّه المبادلة (swap router) المُهيَّأ. |
| 2 | `SwapRouterNotConfigured` | لم يُهيَّأ أي موجِّه مبادلة. |
| 3 | `InvalidSwapParameters` | مبلغ المبادلة، أو زوج الرموز (tokens)، أو الحد الأدنى للمخرجات غير صالح. |
| 4 | `SwapOutputBelowMinimum` | مخرجات الموجِّه أقل من الحد الأدنى المطلوب. |
| 5 | `InsufficientSwapBalance` | التسوية لا تحمل مبلغ الإدخال المطلوب. |
| 6 | `SwapInputNotConsumed` | الموجِّه لم يستهلك مبلغ الإدخال المعتمَد بالضبط. |
| 7 | `InvalidSwapDeadline` | الموعد النهائي للمبادلة منتهٍ أو يتجاوز نافذة الـ300 ثانية. |

## العقود التي لا تملك تعداد خطأ محلي

يُطلق `dispute_resolution_contract` و `identity_reputation_contract`
`FaniLabError` حصريًا — ابحث عن أي رمز خطأ يُرجعانه في الجدول المشترك أعلاه.

## تفسير خطأ خام

بالنظر إلى `Error(Contract, #N)`، حدِّد أي استدعاء عقد أطلقه. حُلّ الأخطاء
الخاصة بعقد معيّن مقابل جدول ذلك العقد؛ أما أخطاء `FaniLabError` المشتركة
فتستخدم نفس تخطيط الرموز في كل عقد.
