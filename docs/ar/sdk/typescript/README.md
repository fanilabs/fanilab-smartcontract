# حزمة تطوير FaniLab لِـ TypeScript

حزمة تطوير (SDK) مُنمَّطة (typed) للتفاعل مع عقود FaniLab الذكية على Stellar Soroban.

> الحالة: تم تعمّد ترقيم إصدار الحزمة بـ `0.2.0` لتطابق حزم (crates) البروتوكول،
> وهي حاليًا في حالة تنفيذ جزئي. تتضمن مساحة العمل عميلَي الضمان (escrow)
> والتوصيل (delivery) العاملَين، بالإضافة إلى عملاء/أنواع العقود الإضافية
> المُضافة في هذا التحديث، لكن الحزمة لا تُعدّ بعد إصدارًا إنتاجيًا مستقرًا.

## التثبيت

```bash
npm install @fanilab/sdk
```

## دعم بيئات التشغيل

تُعلن الحزمة عن بيئات التشغيل المدعومة في `package.json` (`engines` و `browser`).

| بيئة التشغيل | الدعم | ملاحظات |
|---|---|---|
| Node.js | `>=18` | الهدف الأساسي. تستخدم كائن `Buffer` ومتغيّرات Node العامة المدمجة. |
| المتصفحات | بجهد أفضل (Best-effort) | تتطلب ملحقات التوافق (polyfills) المذكورة أدناه. لا توجد حزمة (bundle) مخصصة للمتصفح حتى الآن. |
| Deno / Bun | غير مُختبَرة | قد تعمل باستخدام أعلام توافق Node؛ غير مدعومة رسميًا. |

### الاستخدام في المتصفح وملحقات التوافق المطلوبة

تعتمد الحزمة على متغيّرات Node العامة (`Buffer`، `process`) وأنواعه. عند
التجميع (bundling) للمتصفح، يجب توفير ملحقات التوافق التالية:

- `Buffer` — مثلًا حزمة `buffer`، مُعرَّضة كمتغيّر عام أو عبر
  `ProvidePlugin`/`define` الخاص بأداة التجميع لديك.
- `process` — مثلًا حزمة `process`، أو بديل بسيط على شكل `{ env: {} }`.

مثال (webpack):

```js
const webpack = require('webpack');

module.exports = {
  plugins: [
    new webpack.ProvidePlugin({
      Buffer: ['buffer', 'Buffer'],
      process: 'process/browser',
    }),
  ],
  resolve: {
    fallback: { buffer: require.resolve('buffer/') },
  },
};
```

مثال (Vite):

```js
// vite.config.js
export default {
  define: { global: 'globalThis' },
  resolve: { alias: { buffer: 'buffer' } },
};
```

### التحقق من استيراد آمن للمتصفح

بعد إعداد ملحقات التوافق، تأكّد من أن الحزمة تُستورَد دون أخطاء في بيئة شبيهة
بالمتصفح:

```bash
node -e "require('@fanilab/sdk'); console.log('sdk import ok')"
```

للتحقق السريع من المتصفح، استورد الحزمة في نقطة دخول أداة التجميع لديك
وتأكّد من نجاح البناء دون أخطاء `Buffer`/`process` غير محلولة.

## حالة الحزمة

هذه الحزمة هي حاليًا معاينة لواجهة برمجية (API) مُنمَّطة، وليست عميل تشغيل
(runtime client) متصلًا. تواقيع (signatures) الدوال المولَّدة موجودة، لكن
طبقة استدعاء Soroban الأساسية غير مكتملة في هذه النسخة من المستودع. تفشل
الأمثلة أدناه عمدًا أثناء التشغيل برسالة واضحة "غير مُنفَّذ" بدلًا من التظاهر
بصمت بأن استدعاءً فعليًا على السلسلة (chain) قد حدث.

### المُنفَّذ مقابل المعاينة فقط

| العميل (Client) | الحالة | ملاحظات |
|---|---|---|
| EscrowClient | معاينة فقط | تواقيع الأنواع وأشكال المعاملات متوفرة؛ الاستدعاء الفعلي (live invocation) غير مُنفَّذ بعد في المثال المُدرَج. |
| DeliveryClient | معاينة فقط | الأمر نفسه بالنسبة إلى دوال التوصيل وحمولات البيانات الوصفية. |
| DisputeResolutionClient | معاينة فقط | دوال دورة حياة النزاع والتصويت والحل مُنمَّطة؛ الاستدعاء الفعلي غير مُنفَّذ بعد. |
| IdentityReputationClient | معاينة فقط | دوال تسجيل الهوية وتقييم السمعة مُنمَّطة؛ الاستدعاء الفعلي غير مُنفَّذ بعد. |
| FleetManagementClient | معاينة فقط | دوال إنشاء الأسطول والعضوية وإدارة السائقين مُنمَّطة؛ الاستدعاء الفعلي غير مُنفَّذ بعد. |
| SettlementClient | معاينة فقط | دوال تجميع التسوية والدفعات مُنمَّطة؛ الاستدعاء الفعلي غير مُنفَّذ بعد. |

## البدء السريع

### تهيئة العملاء (Clients)

```typescript
import {
  EscrowClient,
  DeliveryClient,
  DisputeResolutionClient,
  IdentityReputationClient,
  FleetManagementClient,
  SettlementClient,
} from '@fanilab/sdk';
import { Keypair } from '@stellar/stellar-sdk';

const keypair = Keypair.fromSecret('SXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX');

const invocation = {
  serverUrl: 'https://soroban-testnet.stellar.org',
  networkPassphrase: 'Test SDF Network ; September 2015',
  sourceAccount: 'GA123...',
  signer: keypair,
};
const escrowClient = new EscrowClient('CABC...', invocation);
const deliveryClient = new DeliveryClient('CBDE...', invocation);
const disputeClient = new DisputeResolutionClient('CDIS...', invocation);
const identityClient = new IdentityReputationClient('CIDN...', invocation);
const fleetClient = new FleetManagementClient('CFLT...', invocation);
const settlementClient = new SettlementClient('CSTL...', invocation);
```

### إنشاء ضمان (Escrow)

```typescript
import { EscrowClient } from '@fanilab/sdk';

const client = new EscrowClient('CABC...');

const result = await client.createEscrow({
  sender: 'GA123...',
  recipient: 'GB456...',
  driver: 'GC789...',
  deliveryId: BigInt(1),
  token: 'CCDE...',
  amount: BigInt(1_000_000_000), // 100 XLM (assuming 7 decimals)
  fleetId: BigInt(1),
});
```

### الإفراج عن الضمان (Release Escrow)

```typescript
await client.releaseEscrow({
  caller: 'GA123...',
  deliveryId: BigInt(1),
});
```

### الحصول على تفاصيل الضمان

```typescript
const escrow = await client.getEscrow(BigInt(1));
console.log(escrow.status); // EscrowStatus.Released
console.log(escrow.amount); // BigInt(1_000_000_000)
```

### رفع نزاع وحلّه

```typescript
import { DisputeResolutionClient } from '@fanilab/sdk';

const disputeClient = new DisputeResolutionClient('CDIS...', invocation);

// Open a dispute for a delivery
await disputeClient.raiseDispute({
  caller: 'GA123...',
  deliveryId: BigInt(1),
});

// Resolve the dispute in favour of the driver
await disputeClient.resolveDispute({
  caller: 'GADMIN...',
  deliveryId: BigInt(1),
  releaseToDriver: true,
});

const dispute = await disputeClient.getDispute(BigInt(1));
console.log(dispute.status); // DisputeStatus.Resolved
```

### إدارة أسطول

```typescript
import { FleetManagementClient } from '@fanilab/sdk';

const fleetClient = new FleetManagementClient('CFLT...', invocation);

// Create a fleet owned by the caller
const fleetId = await fleetClient.createFleet({
  owner: 'GA123...',
  name: 'Downtown Couriers',
});

// Add a driver to the fleet
await fleetClient.addDriver({
  caller: 'GA123...',
  fleetId,
  driver: 'GC789...',
});

const fleet = await fleetClient.getFleet(fleetId);
console.log(fleet.drivers); // ['GC789...']
```

## معالجة الأخطاء

تعرض الحزمة إخفاقات العقد كتعدادات أخطاء (error enums) مُنمَّطة بحيث يمكن
للمستدعين التفرّع بناءً على أنماط إخفاق محدَّدة بدلًا من تحليل النصوص. يُصدِّر
كل عميل تعداد الخطأ الخاص به (على سبيل المثال `EscrowError` و
`DeliveryError` و `DisputeResolutionError` و `FleetManagementError` و
`SettlementError`).

```typescript
import { EscrowClient, EscrowError } from '@fanilab/sdk';

try {
  await client.releaseEscrow({ caller: 'GA123...', deliveryId: BigInt(1) });
} catch (err) {
  if (err instanceof EscrowError) {
    switch (err.code) {
      case EscrowErrorCode.Unauthorized:
        console.error('Caller is not allowed to release this escrow');
        break;
      case EscrowErrorCode.EscrowNotFound:
        console.error('No escrow exists for this delivery');
        break;
      case EscrowErrorCode.InvalidState:
        console.error('Escrow is not in a releasable state');
        break;
      default:
        throw err;
    }
  } else {
    throw err;
  }
}
```

## مرجع الواجهة البرمجية (API)

### EscrowClient

#### الدوال (Methods)

##### `init(params: InitParams, options?: ContractInvokeOptions): Promise<void>`
تهيئة عقد الضمان بإعدادات المسؤول (admin) والرسوم.

**المعاملات:**
- `params.admin`: عنوان المسؤول
- `params.token`: عنوان عقد الرمز (token)
- `params.platformFeeBps`: رسم المنصة بنقاط الأساس (0-1000)

##### `createEscrow(params: CreateEscrowParams, options?: ContractInvokeOptions): Promise<string>`
إنشاء ضمان جديد لتوصيل.

**المعاملات:**
- `params.sender`: العنوان المموِّل للضمان
- `params.recipient`: العنوان المستلِم لتأكيد التوصيل
- `params.driver`: عنوان سائق التوصيل
- `params.deliveryId`: معرّف التوصيل الفريد
- `params.token`: عنوان عقد الرمز (token)
- `params.amount`: مبلغ الضمان بوحدات الرمز
- `params.fleetId`: (اختياري) معرّف الأسطول إذا كان السائق جزءًا من أسطول

##### `releaseEscrow(params: ReleaseEscrowParams, options?: ContractInvokeOptions): Promise<void>`
الإفراج عن الأموال المضمونة للسائق بعد تأكيد التوصيل.

**المعاملات:**
- `params.caller`: المستدعي المخوَّل (المسؤول أو المستلِم)
- `params.deliveryId`: معرّف التوصيل

##### `refundEscrow(params: RefundEscrowParams, options?: ContractInvokeOptions): Promise<void>`
استرداد الأموال المضمونة إلى المُرسِل.

**المعاملات:**
- `params.caller`: المستدعي المخوَّل (المسؤول أو المُرسِل)
- `params.deliveryId`: معرّف التوصيل

##### `raiseDispute(params: RaiseDisputeParams, options?: ContractInvokeOptions): Promise<void>`
رفع نزاع على ضمان.

**المعاملات:**
- `params.caller`: رافع النزاع (المُرسِل أو المستلِم أو السائق)
- `params.deliveryId`: معرّف التوصيل

##### `resolveDispute(params: ResolveDisputeParams, options?: ContractInvokeOptions): Promise<void>`
حل نزاع بالإفراج عن الأموال للسائق أو استردادها للمُرسِل.

**المعاملات:**
- `params.caller`: عنوان المسؤول (مطلوب)
- `params.deliveryId`: معرّف التوصيل
- `params.releaseToDriver`: `true` لدفع السائق، `false` لاسترداد المُرسِل

##### `resolveDisputeSplit(params: ResolveDisputeSplitParams, options?: ContractInvokeOptions): Promise<void>`
حل نزاع بتقسيم الأموال بين المُرسِل والسائق.

**المعاملات:**
- `params.caller`: عنوان المسؤول (مطلوب)
- `params.deliveryId`: معرّف التوصيل
- `params.senderShareBps`: حصة المُرسِل بنقاط الأساس (0-10000)

##### `getPlatformFee(): Promise<number>`
الحصول على رسم المنصة الحالي بنقاط الأساس.

##### `getAdmin(): Promise<string>`
الحصول على عنوان المسؤول
