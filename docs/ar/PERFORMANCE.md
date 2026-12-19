# دليل تحسين الأداء

## نظرة عامة

يغطي هذا الدليل تحسين الأداء لعقود FaniLab الذكية على Stellar Soroban.

## نموذج موارد Soroban

### الموارد المتتبَّعة
1. **تعليمات المعالج (CPU)**: التكلفة الحسابية
2. **الذاكرة**: استخدام الذاكرة العشوائية أثناء التنفيذ
3. **التخزين**: عمليات القراءة/الكتابة لمداخل الـ ledger
4. **الأحداث**: تكلفة إصدار الأحداث الإضافية

### الحدود
- الحجم الأقصى للعقد: 64 كيلوبايت (WASM)
- أقصى عدد تعليمات لكل استدعاء: قابل للتهيئة
- الذاكرة القصوى: 40 ميغابايت
- أقصى عدد مداخل ledger: 256 لكل معاملة

## استراتيجيات التحسين

### 1. تقليل عمليات التخزين

**سيئ**:
```rust
for i in 0..100 {
    env.storage().persistent().set(&i, &value);
}
```

**جيد**:
```rust
let batch: Vec<Value> = collect_values();
env.storage().persistent().set(&key, &batch);
```

### 2. استخدام أنواع التخزين المناسبة

- **Instance**: إعدادات العقد، المسؤول
- **Persistent**: بيانات المستخدم، سجلات التوصيل
- **Temporary**: بيانات الجلسة (غير مستخدمة حاليًا)

### 3. تحسين هياكل البيانات

**قبل**:
```rust
pub struct DeliveryRecord {
    pub field1: String,
    pub field2: String,
    pub field3: String,
    // سلاسل نصية كثيرة = تخزين كبير
}
```

**بعد**:
```rust
pub struct DeliveryRecord {
    pub field1: Symbol,  // أصغر من String
    pub field2: u64,     // أعداد صحيحة مدمجة
    // الحقول الأساسية فقط
}
```

### 4. تجميع العمليات (Batch Operations)

تجميع العمليات المترابطة:
```rust
pub fn batch_create_deliveries(env: Env, deliveries: Vec<DeliveryMetadata>) {
    for metadata in deliveries {
        // المعالجة ضمن معاملة واحدة
    }
}
```

### 5. التحميل الكسول (Lazy Loading)

لا تُحمِّل بيانات غير ضرورية:
```rust
// جلب ما تحتاجه فقط
pub fn get_delivery_status(env: Env, id: DeliveryId) -> DeliveryStatus {
    let record: DeliveryRecord = env.storage().persistent().get(&id)?;
    record.status  // لا تُرجِع السجل الكامل
}
```

## تحليل استهلاك الغاز (Gas Profiling)

### قياس تكاليف الدوال

```bash
# النشر على Testnet
stellar contract deploy --wasm contract.wasm --network testnet

# الاستدعاء مع تتبّع الرسوم
stellar contract invoke \
  --id $CONTRACT_ID \
  --network testnet \
  --fee 1000000 \
  -- function_name

# تحقق من المعاملة لمعرفة الرسوم الفعلية المستخدمة
```

### اختبارات القياس المرجعي (Benchmark)

مثال `Env::cpu_instructions()` غير صالح في Soroban SDK 27؛ حيث تعرض بيئة الاختبار المضيفة عناصر التحكم في التكلفة والميزانية عبر `env.cost_estimate()`، وليس عبر دالة `cpu_instructions()` مباشرة. استخدم واجهة ميزانية المضيف (host budget API) لضبط حدود الموارد، وقارن الرسوم الفعلية أو مخرجات ميزانية المضيف من معاملة مُنشَرة فعليًا بدلًا من محاولة التحقق من عدّاد تعليمات مباشر لكل استدعاء لم يعد موجودًا.

```rust
#[test]
fn benchmark_create_delivery() {
    let env = Env::default();

    // يعرض SDK 27 عناصر التحكم في ميزانية التكلفة هنا بدلًا من
    // دالة الوصول المباشرة `cpu_instructions()`.
    env.cost_estimate().disable_resource_limits();
    env.cost_estimate()
        .budget()
        .reset_limits(1_000_000_000, 1_000_000_000);

    // استدعِ العقد قيد الاختبار وسجِّل الرسوم الناتجة أو مخرجات
    // المضيف لإجراء مقارنة قبل/بعد.
    // let result = contract.create_delivery(...);
    // println!("resource budget reset for benchmark run");
}
```

لتحليل الأداء في بيئة الإنتاج، يُفضَّل استخدام مسار القياس على السلسلة الموصوف أعلاه: النشر على Testnet، واستدعاء الدالة مع تتبّع الرسوم، ومقارنة استخدام موارد المعاملة الناتجة بدلًا من الاعتماد على واجهة برمجية داخل الاختبار تمت إزالتها.

## تحسين حجم العقد

### 1. إزالة الشيفرة غير المستخدمة

```bash
# التحقق من الشيفرة غير المستخدمة
cargo +nightly udeps
```

### 2. تحسين البناء (Build)

```toml
[profile.release]
opt-level = "z"          # التحسين من أجل الحجم
lto = true               # تحسين وقت الربط (Link-time optimization)
codegen-units = 1        # تحسين أفضل
strip = "symbols"        # إزالة رموز التصحيح (debug symbols)
```

### 3. تحسين WASM

```bash
# استخدام wasm-opt
wasm-opt -Oz input.wasm -o output.wasm

# التحقق من تقليل الحجم
ls -lh *.wasm
```

## تحسين الذاكرة

### 1. تجنُّب المصفوفات الكبيرة

```rust
// تجنُّب المجموعات غير المحدودة
pub fn process_all_deliveries(env: Env) {
    // سيئ: يحمِّل كل شيء في الذاكرة
    let all: Vec<Delivery> = load_all(&env);
}

// أفضل: المعالجة على دفعات
pub fn process_delivery_batch(env: Env, start: u64, limit: u32) {
    for id in start..(start + limit as u64) {
        process_delivery(&env, id);
    }
}
```

### 2. إعادة استخدام التخصيصات (Allocations)

```rust
// إعادة استخدام المصفوفة بدلًا من إنشاء مصفوفات جديدة
let mut buffer = Vec::new();
for item in items {
    buffer.clear();
    buffer.push(item);
    process(&buffer);
}
```

## تحسين استدعاءات العقود المتقاطعة

### 1. تقليل الاستدعاءات

```rust
// سيئ: استدعاءات متعددة
let escrow1 = escrow.get_escrow(&id1);
let escrow2 = escrow.get_escrow(&id2);
let escrow3 = escrow.get_escrow(&id3);

// أفضل: استعلام مُجمَّع (إن كان مدعومًا)
let escrows = escrow.get_escrow_batch(&[id1, id2, id3]);
```

### 2. تخزين النتائج مؤقتًا (Caching)

```rust
// تخزين البيانات الخارجية التي يتكرر الوصول إليها
let escrow_address = get_cached_escrow_address(&env);
```

## تحسين مدة البقاء (TTL)

### التمديد بذكاء

```rust
// لا تُمدِّد عند كل قراءة
if needs_extension(&env, &key) {
    env.storage().persistent().extend_ttl(&key, threshold, extend_to);
}

fn needs_extension(env: &Env, key: &StorageKey) -> bool {
    let ttl = env.storage().persistent().get_ttl(key);
    ttl < THRESHOLD
}
```

## تحسين الأحداث

### 1. أحداث مُدمَجة (Compact)

```rust
// بدلًا من السجلات الكاملة، أصدِر المعرّفات فقط
env.events().publish(
    (Symbol::new(&env, "delivery_created"),),
    delivery_id  // المعرّف فقط، وليس السجل بأكمله
);
```

### 2. تجميع الأحداث (Batch Events)

```rust
// حدث واحد للعملية المُجمَّعة
env.events().publish(
    (Symbol::new(&env, "deliveries_processed"),),
    (start_id, end_id, count)
);
```

## اختبار الأداء

### اختبار التحميل (Load Testing)

```rust
#[test]
fn load_test_create_delivery() {
    let env = Env::default();
    
    for i in 0..1000 {
        let result = contract.create_delivery(...);
        assert!(result.is_ok());
    }
}
```

### اختبار الإجهاد (Stress Testing)

```rust
#[test]
fn stress_test_concurrent_operations() {
    // اختبار مع عدد كبير من التوصيلات المتزامنة
    // اختبار مع مبالغ كبيرة
    // اختبار مع انتقالات حالة سريعة
}
```

## مراقبة الأداء

### المقاييس الرئيسية
- متوسط عدد التعليمات لكل دالة
- ذروة استخدام الذاكرة
- معدل نمو التخزين
- زمن استجابة استدعاءات العقود المتقاطعة

### التنبيهات
- دالة تستخدم > 100 مليون تعليمة
- مدخل تخزين > 32 كيلوبايت
- ارتفاع مفاجئ في الذاكرة > 10 ميغابايت

## أفضل الممارسات

1. **حلِّل أولًا (Profile First)**: قِس قبل التحسين
2. **حسِّن المسارات الساخنة**: ركِّز على الدوال الأكثر استدعاءً
3. **اختبر الأثر**: تحقق من أن التحسين مفيد فعلًا
4. **وثِّق المفاضلات (Tradeoffs)**: دوّن المفاضلة بين القابلية للقراءة والأداء
5. **قِس بانتظام (Benchmark Regularly)**: تتبَّع الأداء عبر الزمن

## الأخطاء الشائعة الواجب تجنُّبها

### ❌ تجنَّب
- الحلقات غير المحدودة
- التكرار العميق (Recursion)
- دمج السلاسل النصية الكبيرة
- النسخ المفرط (Cloning)
- قراءات التخزين غير الضرورية

### ✅ يُفضَّل
- التكرارات المحدودة (Bounded iterations)
- الحلول التكرارية (Iterative)
- المخازن المؤقتة المُخصَّصة مسبقًا
- تمرير المراجع (Reference passing)
- القيم المخزَّنة مؤقتًا (Cached)

## قائمة فحص الأداء

- [ ] حجم العقد < 60 كيلوبايت
- [ ] لا توجد حلقات غير محدودة
- [ ] عمليات التخزين مُقلَّلة إلى أدنى حد
- [ ] إدارة مدة البقاء (TTL) فعّالة
- [ ] الأحداث مُدمَجة
- [ ] استدعاءات العقود المتقاطعة محسَّنة
- [ ] تم تحليل استخدام الذاكرة
- [ ] تم اختبار التحميل ببيانات واقعية

---

**آخر تحديث**: يناير 2026
