# سياسة اعتماديات حزمة SDK بلغة TypeScript

تُبقي حزمة SDK بلغة TypeScript على الإصدار الرئيسي المتوافق الحالي من `@stellar/stellar-sdk`
حتى تتم ترقية عميل استدعاء الـSDK والتحقق منه مقابل إصدار رئيسي أحدث. لذلك فإن النطاق
الحالي `^17.0.0` مقصود عن قصد وليس تثبيتًا قديمًا لم تتم مراجعته.

ملف `sdk/typescript/package-lock.json` المُثبَّت هو مصدر إعادة الإنتاج (reproducibility source)
لعمليات تثبيت SDK. يراقب Dependabot المسار `/sdk/typescript` أسبوعيًا ويمكنه تحديث كلٍّ من
نطاق البيان (manifest range) وملف القفل (lockfile)؛ يجب أن يُثبِّت نظام CI باستخدام
`npm ci` عندما تُفعَّل تغطية CI لحزمة SDK.

## بيئات التشغيل المدعومة

تُعلن حزمة SDK عن عقد بيئة التشغيل الخاص بها في `sdk/typescript/package.json`:

- **Node.js**: `>=18` (مُعلَن عبر `engines.node`). الإصدار Node 18 هو الحد الأدنى
  لأن حزمة SDK تعتمد على الدوال العامة `fetch` و`AbortController` و`structuredClone`
  المتوفرة ابتداءً من ذلك الإصدار.
- **المتصفحات**: المتصفحات الدائمة التحديث الحديثة (Chrome وEdge وFirefox وSafari)
  التي تدعم ES2020 وواجهة Fetch API. تكشف الحزمة مدخلًا آمنًا للمتصفح عبر حقلي
  `browser` و`exports` بحيث تُحلِّل أدوات التجميع (bundlers) بناءً لا يعتمد على
  المتغيرات العامة الخاصة بـNode فقط.

## أنماط استهلاك الوحدات المدعومة

تدعم حزمة SDK كلًّا من مستهلكي CommonJS وES modules. يُعلن `sdk/typescript/package.json`
عن هذا العقد صراحةً:

- **CommonJS** (`require`) — يُحلّ عبر شرط `require` في خريطة `exports`، مع العودة
  إلى الحقل العلوي `main` للمستهلكين الذين لا يحترمون `exports`.
- **ESM** (`import`) — يُحلّ عبر شرط `import` في خريطة `exports`.
- **أنواع TypeScript** — تُحلّ عبر شرط `types` في خريطة `exports`، مع الاحتفاظ
  بالحقل العلوي `types` للتحليل القديم (legacy resolution).

يتم الاحتفاظ بالحقلين العلويين `main` و`types` إلى جانب `exports` حتى تستمر الأدوات
القديمة والمستهلكون الذين يتجاهلون `exports` في تحليل الحزمة بنجاح.

## ملء الفجوات المطلوبة (Polyfills)

يستخدم مصدر SDK `Buffer` والمتغيرات العامة على طراز Node. عند الاستهداف إلى المتصفحات،
يجب على المستهلكين توفير ملء الفجوات التالية (يمكن لمعظم أدوات التجميع مثل Vite
وwebpack وesbuild حقنها تلقائيًا):

- `Buffer` — عبر حزمة `buffer` (`globalThis.Buffer = Buffer`).
- `process` — عبر حزمة `process`، على الأقل `process.env`.
- `global` — اسم مستعار (alias) لـ`globalThis` حيثما أُشير إليه.

لا يحتاج مستهلكو Node.js إلى أي ملء فجوات.

## التحقق من المدخل الآمن للمتصفح

بعد تثبيت حزمة SDK، تأكّد من أن مدخل المتصفح يُحلّ دون جلب وحدات خاصة بـNode فقط:

```sh
cd sdk/typescript
node -e "const p=require('./package.json'); if(!p.browser||!p.exports) process.exit(1); console.log('browser entry:', p.browser)"
```

يجب أن تستورد فحوصات التدخين (smoke checks) المبنية على أدوات التجميع حزمة SDK من
مدخل المتصفح وتتأكد من أن `Buffer`/`process` لا يُشار إليهما إلا عبر ملء الفجوات الموثَّق.

## التحقق من أنماط استهلاك الوحدات من مستهلك مُعبَّأ (Packed Consumer)

للتأكد من أن كلا النمطين المدعومين يُحلّان من الحزمة المنشورة، عبِّئ حزمة SDK
واستوردها من مستهلك مؤقت (throwaway consumer) في كل نمط. يُقصَد تشغيل هذه الأوامر يدويًا
(أو ضمن مهمة تدخين مخصصة) — وهي موثَّقة هنا بدلًا من تنفيذها كجزء من هذا التغيير:

```sh
# 1. إنتاج الملف المضغوط (tarball) المُعبَّأ
cd sdk/typescript
npm pack --pack-destination /tmp

# 2. مستهلك CommonJS
mkdir -p /tmp/cjs-consumer && cd /tmp/cjs-consumer
npm init -y
npm install /tmp/stellar-sdk-*.tgz
node -e "const sdk = require('@stellar/stellar-sdk'); if (!sdk) process.exit(1); console.log('CJS ok')"

# 3. مستهلك ESM
mkdir -p /tmp/esm-consumer && cd /tmp/esm-consumer
npm init -y
npm pkg set type=module
npm install /tmp/stellar-sdk-*.tgz
node --input-type=module -e "import * as sdk from '@stellar/stellar-sdk'; if (!sdk) process.exit(1); console.log('ESM ok')"
```

يجب أن ينجح كلا الأمرين حتى يُعتبر عقد الوحدات مستوفًى. إذا فشل أحد النمطين، يجب
تصحيح خريطة `exports` في `sdk/typescript/package.json` قبل الإصدار.
