# دليل ترحيل العقد (Contract Migration Guide)

> **النطاق:** يغطي هذا الدليل **ترحيل الحالة (state migration)** — أي تحويل بيانات التخزين على السلسلة عندما تغيّر ترقية العقد هياكل البيانات. وهو لا يغطي العملية الميكانيكية لنشر ملف WASM جديد؛ إذ يُتناول ذلك في [دليل الترقية](../UPGRADE_GUIDE.md).
>
> **مستند ذو صلة:** [UPGRADE_GUIDE.md](../UPGRADE_GUIDE.md) — خطوات النشر التي تسبق أو تصاحب ترحيل الحالة (البناء، النشر، الاختبار، إجراءات التراجع). اقرأ كلا المستندين معًا عند إجراء ترقية تتضمن تغييرات جذرية (breaking changes).

## نظرة عامة

عند ترقية عقود Soroban، قد تحتاج إلى تحويل الحالة الحالية لتتوافق مع هياكل البيانات الجديدة. يقدِّم هذا الدليل أنماطًا مُختبَرة لإجراء عمليات الترحيل هذه بأمان.

> **ملاحظة حول `migrate_to_v2`:** نمط الدالة `migrate_to_v2` الموضَّح في هذا الدليل هو نمط **طموح (aspirational)**. لا يُنفِّذ أي عقد إنتاجي في هذا المستودع هذا النمط حاليًا، ولا يستدعي `update_current_contract_wasm`. يُتابَع تنفيذ أدوات الترحيل في القضية رقم [#81](https://github.com/fanilabs/fanilab-smartcontract/issues/81). توثّق الأنماط أدناه التصميم المقصود حتى يمكن تنفيذها بشكل صحيح عندما يُنجَز ذلك العمل.

## نمط الترحيل

يتضمن النمط الأساسي لترحيل العقد ثلاث خطوات:

1. **قراءة الحالة القديمة** من التخزين الدائم (persistent) أو تخزين النسخة (instance)
2. **التحويل إلى الصيغة الجديدة** باستخدام منطق الترحيل الخاص بك
3. **حفظ الحالة الجديدة** مرة أخرى في التخزين

## مثال: ترحيل إعدادات البروتوكول

### السيناريو

أنت بصدد ترقية عقد الضمان (escrow) الخاص بك، وتحتاج إلى إضافة حقل جديد `max_escrow_amount` إلى هيكل `ProtocolConfig`. تحتوي العقود الحالية على الصيغة القديمة بدون هذا الحقل.

### دالة الترحيل

```rust
pub fn migrate_to_v2(env: Env) {
    let admin = get_admin(&env);
    admin.require_auth();

    // قراءة الإعدادات القديمة
    let old_config: ProtocolConfig = env
        .storage()
        .instance()
        .get(&StorageKey::ProtocolConfig)
        .expect("Config not found");

    // التحويل إلى الصيغة الجديدة مع قيمة افتراضية للحقل الجديد
    let new_config = ProtocolConfigV2 {
        token: old_config.token,
        platform_fee_bps: old_config.platform_fee_bps,
        protocol_version: 2,
        slippage_tolerance_bps: old_config.slippage_tolerance_bps,
        max_escrow_amount: 1_000_000_000_000, // الحد الأقصى الافتراضي 1 مليار
    };

    // حفظ الإعدادات الجديدة
    env.storage()
        .instance()
        .set(&StorageKey::ProtocolConfigV2, &new_config);

    env.events().publish(
        (Symbol::new(&env, "ProtocolMigrated"),),
        (admin, 2u32),
    );
}
```

### اختبار الترحيل

احرص دائمًا على تضمين اختبار يقوم بما يلي:
1. زرع حالة بالصيغة القديمة
2. استدعاء دالة الترحيل
3. التحقق من أن الصيغة الجديدة مملوءة بشكل صحيح بدون أي فقدان للبيانات

```rust
#[test]
fn test_protocol_config_migration_preserves_data() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = env.register_stellar_asset_contract_v2(token_admin).address();

    // إعداد الحالة القديمة
    client.init(&admin, &token, &250);

    let original_fee = client.get_platform_fee();
    let original_slippage = client.get_slippage_tolerance();

    // محاكاة الترحيل
    client.migrate_to_v2(&admin);

    // التحقق من الحفاظ على الحالة
    assert_eq!(client.get_platform_fee_v2(), original_fee);
    assert_eq!(client.get_slippage_tolerance_v2(), original_slippage);
    assert_eq!(client.get_protocol_version(), 2);
}
```

## أفضل الممارسات

1. **اشترط دائمًا تفويض المسؤول** - ينبغي أن تتطلب عمليات الترحيل توقيع المسؤول لمنع تغييرات الحالة غير المصرَّح بها
2. **ضمِّن رقم إصدار الترحيل** - تتبَّع إصدار الترحيل الذي يوجد عليه العقد للتعامل مع ترقيات متعددة
3. **أصدِر حدث ترحيل** - سجِّل وقوع عمليات الترحيل لأغراض المراقبة
4. **اختبر الحفاظ على البيانات** - تحقق من عدم فقدان أي بيانات أثناء التحويل
5. **وفِّر خطة للتراجع** - وثِّق كيفية التعافي إذا فشل الترحيل
6. **قراءات متوافقة مع الإصدارات السابقة** - ادعم قراءة كل من الصيغة القديمة والجديدة أثناء فترة الانتقال إذا لزم الأمر

## أنماط شائعة

### الترحيل متعدد الخطوات

للعمليات المعقدة التي تشمل كيانات متعددة:

```rust
pub fn migrate_to_v2_batch(env: Env) {
    let admin = get_admin(&env);
    admin.require_auth();

    // ترحيل الإعدادات العامة
    migrate_protocol_config(&env);

    // ترحيل جميع سجلات التوصيل
    for delivery_id in get_all_delivery_ids(&env) {
        migrate_delivery_record(&env, delivery_id);
    }

    // وضع علامة على اكتمال الترحيل
    env.storage()
        .instance()
        .set(&DataKey::MigrationVersion, &2u32);
}
```

### الترحيل التدريجي

بالنسبة للحالات الكبيرة جدًا، يُستحسن الترحيل على مراحل:

```rust
pub fn migrate_batch(env: Env, start_index: u32, batch_size: u32) {
    let admin = get_admin(&env);
    admin.require_auth();

    let delivery_ids = get_all_delivery_ids(&env);
    let end_index = (start_index + batch_size).min(delivery_ids.len());

    for i in start_index..end_index {
        if let Some(delivery_id) = delivery_ids.get(i) {
            migrate_delivery_record(&env, delivery_id);
        }
    }

    // حفظ التقدُّم
    env.storage()
        .instance()
        .set(&DataKey::MigrationProgress, &end_index);
}
```

## قائمة فحص الاختبار

- [ ] دالة الترحيل تتطلب تفويضًا
- [ ] تُقرأ الحالة القديمة بشكل صحيح
- [ ] تُحوَّل الحالة الجديدة بشكل صحيح
- [ ] تُحفَظ الحالة الجديدة بشكل صحيح
- [ ] لا تُفقَد أي بيانات أثناء التحويل
- [ ] يُصدَر حدث الترحيل
- [ ] يُحدَّث حقل الإصدار
- [ ] تستخدم العمليات اللاحقة الصيغة الجديدة
- [ ] إجراء التراجع موثَّق

## خطوات النشر

1. **نشر شيفرة العقد الجديدة** مع دالة الترحيل
2. **تشغيل الترحيل** عبر معاملة مصرَّح بها من المسؤول
3. **التحقق من الحالة** بقراءة القيم الرئيسية
4. **تشغيل مجموعة الاختبارات الكاملة** مقابل الحالة الحية
5. **مراقبة الأحداث** لرصد أي مشكلات
6. **الإبقاء على الشيفرة القديمة متاحة** للتراجع إذا لزم الأمر

## إجراء التعافي

إذا فشل الترحيل أو احتاج إلى التراجع:

1. **إيقاف البروتوكول مؤقتًا** لمنع معاملات جديدة
2. **نشر الإصدار السابق من العقد** إن أمكن
3. **الاستعادة من نسخة احتياطية** إذا كانت الحالة تالفة
4. **توثيق الحادثة** لتحليل ما بعد الحادثة
5. **تصميم ترحيل محسَّن** للمحاولة التالية

---

**آخر تحديث**: يوليو 2026
