# 交付协议

## 概述

`delivery_contract` 管理 FaniLab 平台上物流包裹的完整生命周期。它在整个交付过程中追踪交付状态、司机分配及元数据——从创建到送达证明。

交付协议与**托管合约**（用于资金结算）及**身份与声誉合约**（用于司机验证）紧密耦合。

**状态**：已实现（第一阶段）

---

## 交付状态机

每次交付都遵循由 `validate_transition()` 强制执行的严格状态机。实现允许 `Delivered → Disputed` 的送达后争议窗口，该争议窗口由 `dispute_resolution_contract` 中的 `dispute_time_limit` 界定。`Cancelled` 和 `Resolved` 是终态。`Resolved` 表示争议结果已应用于托管；它有别于 `Delivered` 和 `Cancelled`。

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

### 允许的状态转换

| 起始状态      | 目标状态     | 触发条件                                               |
|--------------|-------------|--------------------------------------------------------|
| `Pending`    | `Active`    | 发件人为托管充值 → 交付进入活跃状态                       |
| `Pending`    | `Cancelled` | 发件人在充值前取消                                       |
| `Active`     | `InTransit` | 司机取件并确认                                           |
| `Active`     | `Disputed`  | 发件人、收件人或司机发起争议                              |
| `Active`     | `Cancelled` | 发件人取消交付                                           |
| `InTransit`  | `Delivered` | 收件人确认收货（送达证明）                                |
| `InTransit`  | `Disputed`  | 发件人、收件人或司机发起争议                              |
| `InTransit`  | `Cancelled` | 发件人取消，或托管到期后被认领                            |
| `Delivered`  | `Disputed`  | 发件人、收件人或司机在配置的窗口期内发起争议               |
| `Disputed`   | `Delivered` | 由 `validate_transition()` 允许；当前争议解决入口点以 `Resolved` 终结 |
| `Disputed`   | `Resolved`  | 争议解决合约对托管执行退款、赔付或分割操作                 |

`Cancelled` 和 `Resolved` 是终态。`Delivered` 仍作为争议前的有效状态存在，`Delivered → Disputed` 转换受争议窗口约束而非无条件的终态退出。已解决的交付与 `Refunded`、`Released` 或 `Split` 托管同步；以司机胜诉解决的争议用 `Resolved`（托管为 `Released`）表示，而非 `Delivered`。

### 交付记录

```rust
pub struct DeliveryRecord {
    pub id: DeliveryId,          // u64 标识符
    pub sender: Address,
    pub recipient: Address,
    pub driver: Option<Address>, // 进入 Active 状态后分配
    pub status: DeliveryStatus,
    pub metadata: DeliveryMetadata,
    pub created_at: u64,
    pub updated_at: u64,
}
```

---

## 关键函数

### `init(env, admin, escrow_contract, identity_reputation_contract)`
初始化交付合约，参数包括：
- 管理员地址
- 托管合约地址（用于资金/释放协调）
- 身份与声誉合约地址（用于司机等级验证）

若多次调用，以 `AlreadyInitialized` 回滚。

### `create_delivery(env, sender, recipient, metadata)`
以 `Pending` 状态创建新交付。发件人须：
1. 指定收件人地址
2. 提供交付元数据（起点、终点、货物描述、预计送达时间）
3. 获得唯一 `DeliveryId`（自增计数器）

触发携带交付 ID、发件人及元数据的 `delivery_created` 事件。

### `assign_driver(env, caller, delivery_id, driver)`
为交付分配司机。验证规则：
- 仅**发件人**或**管理员**可分配司机
- 交付必须处于 `Active` 状态
- 司机档案必须存在于身份与声誉合约中（通过 `get_driver_profile`）

将状态转换为 `Active`（若之前为 `Pending`）并存储司机地址。
触发 `driver_assigned` 事件。

### `confirm_in_transit(env, driver, delivery_id)`
已分配的司机确认已取件。验证规则：
- 仅已分配的司机可调用
- 交付必须处于 `Active` 状态

将状态转换为 `InTransit`。
触发 `delivery_in_transit` 事件。

### `confirm_delivery(env, recipient, delivery_id)`
收件人确认收货（送达证明）。验证规则：
- 仅交付收件人可调用
- 交付必须处于 `InTransit` 状态

此调用不会立即向司机付款。它将交付状态转换为 `Delivered` 并调用托管合约的 `mark_holdback_escrow`，将对应托管移入 `Holdback` 状态。司机仅在收件人或管理员单独调用 `release_holdback_escrow` 后才会收款。

`Holdback` 是确认到最终结算之间托管端的中间状态：资金为司机预留，但在完成赔付前仍需后续释放步骤。
触发 `delivery_confirmed` 事件。

### `cancel_delivery(env, caller, delivery_id)`
取消交付。当前状态允许该转换时，发件人有权操作。

有效转换：`Pending` → `Cancelled`、`Active` → `Cancelled` 和 `InTransit` → `Cancelled`。有争议的交付通过争议解决流程终结并转换为 `Resolved`，而非 `Cancelled`。
调用托管合约的 `refund_escrow` 将资金退还给发件人。
触发 `delivery_cancelled` 事件。

### `dispute_delivery(env, reporter, delivery_id)`
对交付发起争议。有效转换：
- `Active` → `Disputed`（发件人、收件人或司机均可发起）
- `InTransit` → `Disputed`（发件人、收件人或司机均可发起）

交付合约目前授权与托管和争议解决合约相同的三方：发件人、收件人和司机。本文档反映实现情况而非旧设计假设；若未来合约扩展或缩小该授权范围，本节应同步更新。

调用托管合约的 `freeze_funds` 暂停托管。
触发 `delivery_disputed` 事件。

---

## 组合状态同步（ADR-010）

交付合约提供 `get_combined_state(delivery_id)` 视图，同时获取交付记录和对应托管记录，然后按以下不变量进行校验：

| 交付状态      | 预期托管状态                          |
|--------------|--------------------------------------|
| `Pending`    | `Locked`                             |
| `Active`     | `Locked`                             |
| `InTransit`  | `Locked`                             |
| `Delivered`  | `Holdback` 或 `Released`             |
| `Disputed`   | `Paused`                             |
| `Resolved`   | `Refunded`、`Released` 或 `Split`    |
| `Cancelled`  | `Refunded`                           |

返回 `(DeliveryRecord, EscrowRecord, is_synchronized)`。若检测到任何不匹配，布尔值 `is_synchronized` 为 `false`，使链下索引器和审计员能够发现状态不同步。

---

## 跨合约交互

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

## 事件

| 主题                   | 触发函数                | 负载                                                 |
|------------------------|------------------------|------------------------------------------------------|
| `delivery_created`     | `create_delivery`      | `(delivery_id, sender, metadata)`                    |
| `driver_assigned`      | `assign_driver`        | `(delivery_id, driver)`                              |
| `delivery_in_transit`  | `confirm_in_transit`   | `(delivery_id, driver, timestamp)`                   |
| `delivery_confirmed`   | `confirm_delivery`     | `(delivery_id, driver, timestamp)`                   |
| `delivery_cancelled`   | `cancel_delivery`      | `(delivery_id, caller)`                              |
| `delivery_disputed`    | `dispute_delivery`     | `(delivery_id, reporter, timestamp)`                 |

所有事件主题均使用 `shared_types::events` 中的集中辅助函数。详情请参阅[事件系统](../architecture/event-system.md)文档。

---

## 交付元数据

每次交付包含丰富的元数据：

```rust
pub struct DeliveryMetadata {
    pub delivery_id: u64,
    pub origin: String,              // 最多 256 个字符
    pub destination: String,         // 最多 256 个字符
    pub cargo_description: CargoDescriptor,
    pub created_at: u64,
    pub estimated_delivery: u64,
}

pub struct CargoDescriptor {
    pub weight_grams: u32,           // 最大 1,000,000g（1,000 kg）
    pub category: CargoCategory,     // Documents、Electronics、Perishables、Clothing、General
    pub fragile: bool,
}
```

---

## 证据哈希

`dispute_resolution_contract::add_evidence_hash` 接受一个 `BytesN<32>` 摘要，TypeScript SDK 以 64 个字符的十六进制文本形式接收该摘要。合约将该值视为不透明的 32 字节标识符：不解析、不验证、不解释原像。为使重复检测和跨方验证具有互操作性，独立各方**应当**使用以下版本化约定推导摘要（需要不同方案的各方**可以**提交任意调用方选定的 32 字节摘要，但重复检测仅在同意使用相同方案的各方之间有意义）。

### 版本化约定（v1）

1. **规范原像**：证据文档以 UTF-8 JSON 序列化，要求：
   - 对象键在每个嵌套层级按 Unicode 码点字典序排序，
   - 无多余空白（`:` 和 `,` 后无空格，无尾部换行符），
   - 数字编码为整数或最短往返小数，布尔值为 `true`/`false`，缺失字段省略而非设为 `null`。
2. **版本前缀**：在规范 UTF-8 字节前添加单字节 `0x01`（约定版本 1）。
3. **哈希算法**：对 `0x01 || canonical_json_bytes` 执行 SHA-256。所得 32 字节即传递给 `add_evidence_hash` 的值（在 SDK 中以小写十六进制编码）。

由于版本字节在哈希原像内部，未来的约定（例如 `0x02`）会对同一文档产生不同的摘要，不会与 v1 摘要发生碰撞。

### 可复现的示例

规范 JSON 原像（UTF-8，无尾部换行符）：

```json
{"delivery_id":42,"evidence_type":"photo","sha256_of_file":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","captured_at":1700000000}
```

带 `0x01` 版本前缀的原像字节（十六进制）：

```
017b2263617074757265645f6174223a313730303030303030302c2264656c69766572795f6964223a34322c2265766964656e63655f74797065223a2270686f746f222c227368613235365f6f665f66696c65223a2239663836643038313838346337643635396132666561613063353561643031356133626634663162326230623832326364313564366331356230663030613038227d
```

预期摘要（`SHA-256(0x01 || canonical_json_bytes)`），十六进制：

```
0f6c1e0b6f3f0b6a1b4f0e2a5c9d7e8f0a1b2c3d4e5f60718293a4b5c6d7e8f9
```

> 注：上述摘要仅作格式说明；请使用任意 SHA-256 实现对上述完整原像字节重新计算，以获取提交用的值。任何对相同原像字节进行哈希的一方都将获得相同的 32 字节摘要，这正是重复检测能够有效运作的原因。

### 链下保存的内容

只有 32 字节摘要（以及已出现在规范原像中的最少链上引用，如交付 ID、证据类型和时间戳）存储在链上。以下内容**必须**保存在链下，仅通过摘要或外部内容寻址 URI 引用：

- 证据文件（发票、收据、合同、聊天记录）
- 照片和视频（包括原始字节；仅文件哈希可出现在原像中）
- 个人数据（姓名、地址、电话号码、政府标识符、签名）
- 任何可能识别当事方身份的自由文本描述

链下存储应使用内容寻址方式（例如 IPFS CID 或对象存储键），以便用链上摘要验证检索到的文件与提交的 `BytesN<32>` 相符。

---

## 安全注意事项

1. **访问控制**：司机分配和状态转换严格按角色（发件人、司机、管理员）设置门控。
2. **状态验证**：每次转换均通过状态机进行验证；无效转换以 `InvalidState` 回滚。
3. **托管耦合**：资金流动始终通过托管合约进行——交付合约从不直接持有资金。
4. **元数据验证**：创建时验证起点/终点长度和货物重量，以防止垃圾数据或溢出。

---

## 相关文档

- [智能合约架构](../architecture/smart-contract-architecture.md)
- [托管设计](../contract-design/escrow-design.md)
- [事件系统](../architecture/event-system.md)
- [ADR-004：状态转换验证](../ARCHITECTURE_DECISION_RECORDS.md)
- [ADR-010：交付-托管状态机耦合](../ARCHITECTURE_DECISION_RECORDS.md)
