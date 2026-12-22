# بنية العقود الذكية لـ FaniLab

يعمل اقتصاد الخدمات اللوجستية اللامركزي الخاص بـ FaniLab بفضل بنية معيارية وآمنة وقابلة للترقية متعددة العقود، مبنية على شبكة Stellar Soroban.

ولضمان الفصل بين الاهتمامات، يُقسَّم النظام إلى **6 عقود ذكية أساسية قابلة للنشر، بالإضافة إلى مكتبة مشتركة واحدة (غير قابلة للنشر)**.

## 1. `shared_types` (مكتبة)
تضم جميع التعدادات (Enums) والبُنى (Structs) وتمثيلات البيانات المشتركة عبر المنصة بأكملها.
- `DeliveryStatus` (Pending، Active، InTransit، Delivered، Disputed، Cancelled، Resolved)
- `EscrowState` (Locked، Holdback، Released، Refunded، Paused، Split)
- `CargoCategory` (Documents، Electronics، Perishables، Clothing، General)
- تعداد `FaniLabError` مع أخطاء التفويض والتحقق
- البُنى الأساسية: `DeliveryRecord`، `EscrowRecord`، `CargoDescriptor`، `DeliveryMetadata`، `DriverProfile`، `UserProfile`، `ProtocolConfig`
- بُنى الأحداث: `DeliveryCreatedEvent`، `EscrowFundedEvent`، `DriverAssignedEvent`، `DeliveryConfirmedEvent`، `EscrowReleasedEvent`، `DeliveryDisputedEvent`، `EscrowRefundedEvent`، `DisputeResolvedEvent`

### دورة حياة التوصيل

تُبلَغ الحالة `Resolved` انطلاقًا من `Disputed` عندما تطبّق تسوية النزاع عملية استرداد أو دفع أو تقسيم على الضمان (escrow). وهي حالة نهائية، مثلها مثل `Cancelled`؛ والنزاع المحسوم لصالح السائق يُمثَّل بالحالة `Resolved` مع ضمان بحالة `Released`.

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

## 2. `delivery_contract`
يدير دورة حياة طرد الشحن اللوجستي.
- **المسؤوليات**: إنشاء التوصيل، تعيين السائقين، تحديثات أثناء النقل، وتأكيد التوصيل.
  > **ملاحظة (المشكلة #306):** تجزئة إثبات التسليم (Proof of Delivery، PoD) **غير مُنفَّذة**. تأخذ الدالة `confirm_delivery` فقط عنوان المستلِم ومعرّف التوصيل؛ ولا يُخزَّن أي دليل إثبات. وأقرب آلية موجودة حاليًا هي `dispute_resolution_contract::add_evidence_hash`، وهي مرتبطة بسياق النزاع تحديدًا. وتُعدّ تجزئة إثبات التسليم كأداة لجوء للسائق ميزةً مخططًا لها مستقبلًا — راجع قائمة المهام المتراكمة (backlog) لمشكلة مخصصة لهذه الميزة.
- **يتفاعل مع**: `identity_reputation_contract` (استدعاء `register_user` عند إنشاء التوصيل، و`increase_reputation` عند التأكيد)، و`escrow_contract` (استدعاء `get_escrow` للتحقق من التمويل قبل وضع علامة أثناء النقل، و`refund_escrow` عند الإلغاء، و`mark_holdback_escrow` عند التأكيد، و`raise_dispute` عند النزاع، و`reclaim_expired_escrow` عبر نقطة الدخول `reclaim_delivery_expired_escrow`).
  > **ملاحظة (المشكلة #307):** لا يستدعي عقد التوصيل الدالة `get_driver_tier` ولا يُجري أي فحص قائم على المستوى (tier) أو إجراءات اعتماد الهوية (KYC) عند التعيين. تتحقق الدالة `assign_driver` فقط من أن المستدعي هو المسؤول (admin) أو السائق نفسه، وأن السائق ليس هو المُرسِل أو المستلِم. ويُتابَع تقييد التعيين حسب المستوى كبند مستقل في قائمة المهام المتراكمة (راجع المشكلة المغلقة #44).

## 3. `escrow_contract`
يدير بدقة الأمان المالي للمنصة.
- **المسؤوليات**: قفل وإصدار واسترداد أصول Stellar (XLM وUSDC وغيرها).
- **يتفاعل مع**: `delivery_contract` (للتحقق من الحالة)، و`dispute_resolution_contract` (للتجميد/الاقتطاع)، و`settlement_contract` (لتوجيه تحويل العملات عبر الحدود).

## 4. `identity_reputation_contract`
يدير ملفات السائقين والأساطيل والمستخدمين.
- **المسؤوليات**: تتبّع درجات السمعة (اتفاقية مستوى الخدمة SLA، والتوصيلات الناجحة، وتكرار النزاعات) التي تؤثر في إمكانية الوصول إلى الوظائف المؤسسية عالية الأجر.
- **يتفاعل مع**: `delivery_contract` (لفرض قبول الوظائف القائم على المستوى).

## 5. `fleet_management_contract`
يمكّن الشركات الصغيرة والمتوسطة في الخدمات اللوجستية المؤسسية.
- **المسؤوليات**: يسمح للمؤسسات بتسجيل الأساطيل، وإضافة السائقين، وتوجيه مدفوعات الضمان مباشرةً إلى محفظة خزينة مالك الأسطول بدلًا من السائق الفردي.
- **يتفاعل مع**: `escrow_contract` (لإعادة توجيه وجهة الدفع).

## 6. `dispute_resolution_contract`
يتعامل مع الحالات الاستثنائية مثل البضائع التالفة أو الطرود المسروقة.
- **المسؤوليات**: تجميد `escrow_contract` لتوصيل معيّن في حال رفع مشكلة. يسمح للمسؤول/الوسيط (Oracle) باقتطاع الأموال، أو فرض الاسترداد، أو تقسيم الأموال.
- **يتفاعل مع**: `escrow_contract` (لتجميد/إلغاء تجميد الأموال)، و`identity_reputation_contract` (لمعاقبة السائقين الذين يخسرون النزاعات).

## 7. `settlement_contract`
يتعامل مع منطق التجارة عبر الحدود.
- **المسؤوليات**: يتفاعل مع صانعي السوق الآليين (AMMs) على Soroban لمبادلة الأصول عند إصدار الضمان. على سبيل المثال: يقفل المُرسِل عملة مستقرة بالنايرا النيجيرية (NGNC)، لكن السائق يفضّل USDC.
- **يتفاعل مع**: `escrow_contract` (يعترض عملية الدفع ويحوّلها عبر منصة تداول لامركزية (DEX) قبل إرسالها إلى السائق).
