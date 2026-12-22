# FaniLab 智能合约 API 参考文档

所有 FaniLab 智能合约的完整 API 文档。

## 目录
- [索引与枚举](#索引与枚举)
- [托管合约](#托管合约)
- [配送合约](#配送合约)
- [纠纷解决合约](#纠纷解决合约)
- [车队管理合约](#车队管理合约)
- [身份与信誉合约](#身份与信誉合约)
- [结算合约](#结算合约)
- [共享类型](#共享类型)

---

## 索引与枚举

该协议支持链上二级索引，使得在无需链下索引器的情况下也能进行高效查询。

### 链上索引

以下记录会在持久化存储中与主记录一并维护二级索引：
- **按发件人查询的配送** —— 由指定发件人发起的所有配送 ID
- **按收件人查询的配送** —— 指定收件人对应的所有配送 ID
- **按司机查询的配送** —— 指派给指定司机的所有配送 ID
- **按发件人查询的托管** —— 由指定发件人发起的所有托管配送 ID
- **按收件人查询的托管** —— 指定收件人对应的所有托管配送 ID
- **按司机查询的托管** —— 指派给指定司机的所有托管配送 ID
- **车队名册** —— 车队中所有司机（待确认及已激活）

这些索引由各自对应的合约自动维护，并设有上限以防止存储无限增长（每个索引最多 10,000 条记录）。

#### 查询函数

**配送合约：**
- `get_deliveries_by_sender(sender: Address) -> Vec<DeliveryId>` —— 按发件人查询的所有配送
- `get_deliveries_by_recipient(recipient: Address) -> Vec<DeliveryId>` —— 发往指定收件人的所有配送
- `get_deliveries_by_driver(driver: Address) -> Vec<DeliveryId>` —— 指派给指定司机的所有配送
- `get_deliveries_page(owner: Address, kind: u32, offset: u32, limit: u32) -> Vec<DeliveryId>` —— 从某个配送索引中获取一页数据

**托管合约：**
- `get_escrows_by_sender(sender: Address) -> Vec<u64>` —— 按发件人查询的所有托管配送 ID
- `get_escrows_by_recipient(recipient: Address) -> Vec<u64>` —— 收件人对应的所有托管配送 ID
- `get_escrows_by_driver(driver: Address) -> Vec<u64>` —— 司机对应的所有托管配送 ID
- `get_escrows_page(owner: Address, kind: u32, offset: u32, limit: u32) -> Vec<u64>` —— 从某个托管索引中获取一页数据

**车队管理合约：**
- `get_fleet_roster(fleet_id: FleetId, offset: u32, limit: u32) -> Vec<Address>` —— 获取车队中活跃司机的一页数据（limit 会被限制在 100 以内）

### 分页说明

当索引数据超过一页时，请使用 `get_deliveries_page` 和 `get_escrows_page` 进行检索。两者都接受一个从零开始的 `offset`，以及一个会被限制在 100 以内的 `limit`；请求后续分页时，将 offset 增加上一次返回的记录数量即可（例如，limit 为 100 时，依次使用 offset 0、100、200）。`kind` 用于选择索引类型：`0` = 按发件人，`1` = 按收件人，`2` = 按司机。当所有者未知或 offset 超出末尾时，将返回一个空向量。非分页版本的发件人/收件人/司机查询函数适用于规模较小的索引，但最多只会返回前 100 条记录；如需枚举更大规模的索引，请使用分页方法。

### 过渡方案：事件重放索引

对于需要进行高级查询（例如：特定日期范围内的配送、按货物类别筛选，或分页结果）的链下应用，推荐的过渡方案是**事件重放索引**：

1. **采集事件** —— 从创世账本或某个已知快照开始重放全部合约事件
2. **构建本地索引** —— 维护一个可搜索的数据库（例如 PostgreSQL、Elasticsearch），存放已解析的事件
3. **订阅新事件** —— 通过 Soroban RPC 监听新事件，使本地索引保持最新
4. **本地查询** —— 针对本地索引回答复杂查询

**用于索引的关键事件类型：**
- `delivery_created(delivery_id, sender)` —— 追踪创建时间戳、发件人、货物详情
- `escrow_funded(delivery_id)` —— 追踪托管金额、代币种类
- `driver_assigned(delivery_id, driver)` —— 追踪司机指派情况
- `delivery_confirmed(delivery_id, recipient)` —— 追踪完成状态
- `delivery_disputed(delivery_id, reporter)` —— 追踪纠纷情况
- `invite_accepted(fleet_id, driver)` —— 追踪车队成员关系的变化
- `driver_removed(fleet_id, driver)` —— 追踪司机被移除的情况

**优势：**
- 拥有完整的历史数据与审计轨迹
- 无需修改合约即可实现高级查询
- 高效的分页与过滤能力
- 链下容灾能力（本地索引独立持久化存在）

**劣势：**
- 需要额外的外部基础设施
- 链上与链下状态之间可能存在同步延迟
- 运维复杂度更高

---

## 托管合约

通过锁定资金，为配送提供资金安全保障。

### 初始化

#### `init`
使用管理员及平台设置初始化托管合约。

**参数：**
- `admin: Address` - 拥有特权操作权限的管理员账户
- `token: Address` - 已配置的 Stellar 代币合约；必须实现代币的 `decimals()` 接口
- `platform_fee_bps: u32` - 以基点表示的平台手续费（例如 250 = 2.5%）

**权限：** 合约部署者

**示例：**
```rust
escrow_contract.init(
    &admin_address,
    &token_address,
    250 // 2.5% 手续费
);
```

### 管理员操作

#### `update_platform_fee`
更新平台手续费比例。

**参数：**
- `admin: Address` - 当前管理员地址
- `new_fee_bps: u32` - 以基点表示的新手续费（最高 1000 = 10%）

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidFee` - 手续费超过 10%

**示例：**
```rust
escrow_contract.update_platform_fee(
    &admin_address,
    500 // 5% 手续费
);
```

#### `propose_admin`
发起向新地址转移管理员权限的流程。在被提名管理员接受之前，当前管理员可以通过 `cancel_admin_proposal` 取消该待处理提名。此操作会携带 `(current_admin, new_admin)` 发布 `admin_proposed` 事件。

**参数：**
- `current_admin: Address` - 当前管理员地址
- `new_admin: Address` - 被提名的新管理员

**权限：** 当前管理员

**示例：**
```rust
escrow_contract.propose_admin(
    &current_admin,
    &new_admin_address
);
```

#### `cancel_admin_proposal`
取消待处理的管理员提名。只有当前管理员可以取消，且必须存在一个待处理的提名。此操作会携带 `(current_admin, cancelled_admin)` 发布 `admin_proposal_cancelled` 事件。

**参数：**
- `current_admin: Address` - 当前管理员地址

**权限：** 当前管理员

**错误：**
- `Unauthorized` - 调用者不是当前管理员
- `InvalidState` - 当前没有待处理的管理员提名

**示例：**
```rust
escrow_contract.cancel_admin_proposal(&current_admin);
```

#### `accept_admin`
完成管理员转移（由被提名的管理员调用）。

**参数：**
- `new_admin: Address` - 接受该角色的新管理员

**权限：** 被提名的管理员

**示例：**
```rust
escrow_contract.accept_admin(&new_admin_address);
```

#### `set_settlement_contract`
配置用于货币兑换的结算合约。

**参数：**
- `admin: Address` - 管理员地址
- `settlement_contract: Address` - 结算合约地址

**权限：** 仅限管理员

#### `confirm_settlement_contract`
在时间锁到期后，应用此前提议的结算合约变更。`set_settlement_contract` 仅*提议*变更；此函数才会真正使其生效。如果 `SETTLEMENT_CONTRACT_TIMELOCK_SECONDS`（3 天）窗口期尚未结束，该调用会失败，从而确保被攻破的管理员密钥无法在没有延迟窗口的情况下悄悄重新指向付款目标。完整的时间锁三部曲请参见 [`set_settlement_contract`](#set_settlement_contract)、[`get_pending_settlement_contract`](#get_pending_settlement_contract) 以及 [`clear_settlement_contract`](#clear_settlement_contract)。

**参数：**
- `admin: Address` - 管理员地址

**权限：** 仅限管理员

**错误：**
- `NoPendingSettlementChange` - 当前没有等待确认的结算合约变更提议
- `TimelockNotElapsed` - 3 天时间锁尚未到期

**事件：** `settlement_contract_updated`

**示例：**
```rust
escrow_contract.confirm_settlement_contract(&admin_address);
```

#### `clear_settlement_contract`
取消先前配置的结算合约。取消后，`get_settlement_contract` 将返回 `None`，付款也不再经由结算兑换路由。同时也会移除任何待处理（处于时间锁中）的结算合约变更。在未配置任何结算合约的情况下调用此函数是一个仍会成功的无操作（no-op）。

**参数：**
- `admin: Address` - 管理员地址

**权限：** 仅限管理员

**示例：**
```rust
escrow_contract.clear_settlement_contract(&admin_address);
```

#### `set_fleet_management_contract`
配置在司机付款时所查询的车队管理合约。设置后，对于携带 `fleet_id` 的任意托管，`payout_driver` 都会在该合约上调用 `get_payout_address(driver, fleet_id)`，并将司机的收益发送到其返回的地址。

**参数：**
- `admin: Address` - 管理员地址
- `fleet_contract: Address` - 车队管理合约地址

**权限：** 仅限管理员

**示例：**
```rust
escrow_contract.set_fleet_management_contract(
    &admin_address,
    &fleet_contract_address
);
```

#### `clear_fleet_management_contract`
取消先前配置的车队管理合约（Issue #239），与 `clear_settlement_contract` 相对应。取消后，`get_fleet_management_contract` 将返回 `None`，与车队关联的托管的付款将回退为直接支付给司机本人，而不再经由跨合约的 `get_payout_address` 调用路由。在未配置任何车队管理合约的情况下调用此函数是一个仍会成功的无操作（no-op）。

**参数：**
- `admin: Address` - 管理员地址

**权限：** 仅限管理员

**说明 —— 没有 `clear_dispute_resolution_contract`：** `set_dispute_resolution_contract` 刻意没有对应的清除函数。`freeze_funds` 会将其调用方锁定为已配置的纠纷解决合约，并假定该地址必然存在后才去读取它，因此取消设置会永久性地丧失协议冻结可疑托管的能力。应对行为异常的纠纷合约的正确做法，是使用 `set_dispute_resolution_contract` 将其重新指向另一个地址，而不是移除该集成。

#### `set_dispute_resolution_contract`
配置 `freeze_funds` 所查询的纠纷解决合约。设置后，`freeze_funds` 会通过 `get_driver_preference` 将纠纷委托给它；该地址被要求始终保持存在（见上方说明 —— 没有对应的取消设置函数）。

**参数：**
- `admin: Address` - 管理员地址
- `dispute_contract: Address` - 纠纷解决合约地址

**权限：** 仅限管理员

**示例：**
```rust
escrow_contract.set_dispute_resolution_contract(
    &admin_address,
    &dispute_contract_address
);
```

#### `set_delivery_contract`
配置 `create_escrow` 与 `create_escrows_batch` 用于验证配送完整性而进行跨合约调用的配送合约地址（Issue #295）。此调用只会提议一个新地址；在三天的审查期结束并调用 `confirm_delivery_contract` 之前，当前生效地址保持不变。

配置生效后，两个创建入口函数都会：
1. 确认所提供的 `delivery_id` 对应的配送记录确实存在（若不存在则以 `DeliveryNotFound` 触发 panic，回滚托管的创建，从而防止出现孤立的或被永久占用的配送 ID）。
2. 校验所提供的 `recipient` 与该配送记录一致。
3. **在**司机已被指派（即已调用过 `assign_driver`）的情况下，校验所提供的 `driver` 与该配送记录中的司机一致。如果司机字段仍为 `None`，该项检查将被推迟 —— 因为托管创建可能先于司机指派发生。

当**未**配置该项（即 `get_delivery_contract` 返回 `None`）时，这两个函数的行为与此变更之前完全一致，使该项检查对现有部署而言是完全可选启用的。

**设计说明：** 该项检查会为托管创建这一高频路径增加一次 `get_delivery` 跨合约调用。其带来的完整性收益 —— 防止产生孤立托管以及因参与方不匹配而永久占用某个 `delivery_id` 的托管（由 `DuplicateDelivery` 守卫机制负责） —— 被认为足以抵消那些启用该功能的部署所承担的资源成本。无法承担该开销的部署，可以选择不配置配送合约。

**参数：**
- `admin: Address` - 管理员地址（必须与存储的管理员一致）
- `delivery_contract: Address` - 已部署的 `delivery_contract` 地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是已配置的管理员
- `NotInitialized` - 合约尚未初始化

**事件：** `delivery_contract_change_proposed`；确认后发布 `delivery_contract_updated`。

#### `confirm_delivery_contract`
在三天审查期结束后，应用待处理的配送合约变更。

**参数：** 无

**权限：** 在提议生效时间之后，任何人均可调用

**示例：**
```rust
escrow_contract.set_delivery_contract(
    &admin_address,
    &delivery_contract_address,
);
```

#### `get_delivery_contract`
返回已配置的配送合约地址；若配送校验功能被禁用，则返回 `None`。

**参数：** 无

**返回值：** `Option<Address>`

**示例：**
```rust
let addr: Option<Address> = escrow_contract.get_delivery_contract();
```

#### `update_slippage_tolerance`
更新执行结算兑换时所使用的滑点容忍度（以基点表示）。默认值为 500（5%）；上限为 10000（100%）。

**参数：**
- `admin: Address` - 管理员地址
- `new_slippage_bps: u32` - 以基点表示的新滑点容忍度（最高 10000）

**权限：** 仅限管理员

**事件：** `slippage_tolerance_updated`，携带此前与当前的基点数值

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidFee` - 滑点容忍度超过 10000

**示例：**
```rust
escrow_contract.update_slippage_tolerance(
    &admin_address,
    300 // 3% 滑点容忍度
);
```

#### `set_volume_tiers`
替换用于计算发件人手续费折扣的交易量折扣梯度表。每个梯度将某个发件人交易量阈值（参见 `get_sender_volume`）映射为从基础平台手续费中扣减的折扣（以基点表示）。各梯度的 `volume_threshold` 必须严格递增（不得重复，也不得出现递减），且每个 `discount_bps` 都不得超过平台手续费上限（1000 = 10%）。

**参数：**
- `admin: Address` - 管理员地址
- `tiers: Vec<VolumeTier>` - 有序排列的 `VolumeTier { volume_threshold: u32, discount_bps: u32 }` 列表

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidFee` - 某个梯度的 `discount_bps > 1000`，或各阈值未严格递增（出现重复或递减）

**事件：** `volume_tiers_updated`

**示例：**
```rust
let mut tiers = Vec::new(&env);
tiers.push_back(&VolumeTier { volume_threshold: 0,      discount_bps: 0   });
tiers.push_back(&VolumeTier { volume_threshold: 1_000,  discount_bps: 100 });
tiers.push_back(&VolumeTier { volume_threshold: 10_000, discount_bps: 250 });
escrow_contract.set_volume_tiers(&admin_address, &tiers);
```

#### `set_paused`
紧急熔断开关。暂停期间，将阻止所有会创建新托管或将资金移出合约的操作。

**参数：**
- `admin: Address` - 管理员地址
- `paused: bool` - 新的暂停状态

**权限：** 仅限管理员

**暂停期间被阻止的操作：** `create_escrow`、`create_escrows_batch`、`mark_holdback_escrow`、`release_escrow`、`refund_escrow`、`resolve_dispute`、`resolve_dispute_split`、`release_holdback_escrow`、`reclaim_expired_escrow` —— 每一项都会以 `ProtocolPaused`（错误代码 11）触发 panic。

**暂停期间仍可使用的操作：** `freeze_funds` 与 `raise_dispute`（二者均不转移资金 —— 都只会将某笔托管转入纠纷中的 `Paused` 状态，因此管理员/纠纷合约在事故期间仍可标记可疑托管）以及 `sweep_untracked_balance`（本身就仅限管理员调用，用于找回散落的代币余额）。

**示例：**
```rust
escrow_contract.set_paused(&admin_address, true);  // 停止资金流动
escrow_contract.set_paused(&admin_address, false); // 恢复
```

#### `is_paused`
返回协议当前的暂停状态。

**参数：** 无

**返回值：** `bool`

### 托管生命周期

#### `create_escrow`
为一次配送锁定资金。

**参数：**
- `sender: Address` - 为该托管提供资金的发件人
- `recipient: Address` - 配送收件人
- `driver: Address` - 被指派的司机
- `delivery_id: u64` - 唯一的配送标识符
- `token: Address` - 要锁定的代币
- `amount: i128` - 要锁定的金额

**权限：** 发件人

**错误：**
- `DuplicateDelivery` - 该 delivery_id 已存在对应的托管
- `InsufficientFunds` - 发件人余额不足

**事件：** `escrow_funded`

**示例：**
```rust
escrow_contract.create_escrow(
    &sender,
    &recipient,
    &driver,
    1u64,              // delivery_id
    &usdc_token,       // 代币地址
    50_000_000i128     // 50 USDC（6 位小数）
);
```

#### `release_escrow`
在成功完成配送后，将资金释放给司机。

**参数：**
- `caller: Address` - 收件人或管理员
- `delivery_id: u64` - 配送标识符

**权限：** 收件人或管理员

**错误：**
- `Unauthorized` - 调用者未获授权
- `InvalidState` - 托管不处于 Locked 状态
- `DeliveryNotFound` - 该配送不存在对应的托管
- `InsufficientFunds` - 合约余额不足

**事件：** `escrow_released`

**状态变更：**
- 将（金额 - 平台手续费）转账给司机
- 将平台手续费转账给管理员
- 将托管状态设置为 Released

**示例：**
```rust
escrow_contract.release_escrow(
    &recipient,
    1u64  // delivery_id
);
```

#### `refund_escrow`
将仍可退款的托管资金退还给发件人。

**参数：**
- `caller: Address` - 发件人或管理员
- `delivery_id: u64` - 配送标识符

**权限：**
- 处于 `Locked` 状态时：发件人或管理员
- 处于 `Holdback` 或 `Paused` 状态时：仅限管理员
- 处于 `Released`、`Refunded` 或 `Split` 状态时：以 `InvalidState` 拒绝

**错误：**
- `Unauthorized` - 调用者在该状态下未获授权
- `InvalidState` - 托管不处于 `Locked`、`Paused` 或 `Holdback` 状态
- `DeliveryNotFound` - 该配送不存在对应的托管
- `InsufficientFunds` - 合约余额不足

**事件：** `escrow_refunded`

**信誉影响：** 无。信誉调整仅发生在 `dispute_resolution_contract` 中，该合约位于 `identity_reputation_contract` 的 `AuthorizedContract` 白名单上。此函数此前在从 `Holdback` 状态退款时会直接调用 `decrease_reputation`，但由于托管合约不在该白名单上，该调用会以 `Unauthorized` 回滚 —— 导致所有 Holdback 退款都无法完成，相关托管资金被永久锁定（Issue #468）。用于撤销经纠纷裁决的 Holdback 托管的退款，会改为经由 `resolve_dispute_refund_sender` 完成，由该函数自行施加惩罚。

**示例：**
```rust
// Locked 状态的托管：发件人可自行申请退款。
escrow_contract.refund_escrow(
    &sender,
    1u64  // delivery_id
);

// 存在纠纷 / 处于 holdback 状态的托管：仅限管理员退款。
escrow_contract.refund_escrow(
    &admin,
    2u64  // delivery_id
);
```

#### `raise_dispute`
作为记录中纠纷的一部分，暂停该笔托管。**并非面向用户的入口函数** —— 它由 `delivery_contract::raise_dispute` 在 `dispute_resolution_contract::raise_dispute` 记录 `DisputeCase` 的过程中调用，也可以由纠纷合约直接触发。

**参数：**
- `caller: Address` - 必须是已配置的 `dispute_resolution_contract`
- `delivery_id: u64` - 配送标识符

**权限：** 仅限通过 `set_dispute_resolution_contract` 配置的纠纷解决合约（Issue #445）。此前发件人、收件人或司机都可以直接暂停托管，导致资金在没有可解决纠纷案例的情况下被孤立。

**错误：**
- `NotInitialized` - 未配置纠纷合约
- `Unauthorized` - 调用者不是已配置的纠纷合约
- `InvalidState` - 托管不处于 Locked 或 Holdback 状态

**事件：** `delivery_disputed`

**状态变更：**
- 将托管状态设置为 Paused
- 记录纠纷发起方及时间戳

#### `freeze_funds`
在不转移任何资金的情况下，将处于 `Locked` 或 `Holdback` 状态的托管转入存在纠纷的 `Paused` 状态。这是 `raise_dispute` 在托管侧的对应函数，仅限已配置的纠纷解决合约调用，以确保只有纠纷相关机制才能触发该操作。

**参数：**
- `caller: Address` - 必须等于已配置的纠纷解决合约
- `delivery_id: u64` - 配送标识符

**权限：** 仅限已配置的纠纷解决合约

**返回值：** 无

**错误：**
- `Unauthorized` - `caller` 不是已配置的纠纷解决合约
- `NotInitialized` - 尚未配置纠纷解决合约
- `InvalidState` - 托管处于 `Released`、`Refunded` 或 `Split` 状态；此时资金已经转出，冻结它们会使纠纷合约留下一个无法解决的 `DisputeCase`
- `DeliveryNotFound` - 该 delivery_id 不存在对应的托管

**事件：** `funds_frozen` —— `(caller, timestamp)`

**说明：**
- 冻结一笔已处于 `Paused` 状态的托管是一个有明确定义且安全的无操作（no-op）。纠纷流程可以合法地两次到达 `Paused` 状态（`Delivered → Disputed` 之后，此前某次直接的 `raise_dispute` 调用已经冻结了该托管），第二次冻结不能导致所在的纠纷事务回滚。
- 刻意**未**受协议暂停状态的限制：该函数从不转移资金，因此即便协议因无关事故而被整体暂停，仍可冻结某笔可疑托管。
- 被冻结的托管会回退为由管理员仲裁 —— 它会被排除在 `release_expired_holdback` 之外，该函数仅接受 `Holdback` 状态。

#### `resolve_dispute`
管理员裁决：将资金释放给司机，或退还给发件人。

**参数：**
- `caller: Address` - 管理员地址
- `delivery_id: u64` - 配送标识符
- `release_to_driver: bool` - true = 释放给司机，false = 退还

**权限：** 仅限管理员

对于金额至少达到 1,000,000 原始代币单位的托管，管理员的直接调用会被拒绝；高额裁决必须经由 `dispute_resolution_contract`，并获得两名不同调解员的批准。

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - 托管不处于 Paused 状态

**事件：** `dispute_resolved`、`escrow_released` 或 `escrow_refunded`

**示例：**
```rust
escrow_contract.resolve_dispute(
    &admin,
    1u64,   // delivery_id
    true    // true = 释放给司机
);
```

#### `resolve_dispute_split`
管理员裁决：在发件人与司机之间拆分资金。

**参数：**
- `caller: Address` - 管理员地址
- `delivery_id: u64` - 配送标识符
- `sender_share_bps: u32` - 以基点表示的发件人份额（0-10000）

**权限：** 仅限管理员

对于金额至少达到 1,000,000 原始代币单位的托管，管理员的直接调用会被拒绝；高额裁决必须经由 `dispute_resolution_contract`，并获得两名不同调解员的批准。

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - 托管不处于 Paused 状态
- `InvalidFee` - sender_share_bps > 10000

**事件：** `dispute_resolved`

**示例：**
```rust
escrow_contract.resolve_dispute_split(
    &admin,
    1u64,    // delivery_id
    6000     // 发件人 60%，司机 40%
);
```

#### `mark_holdback_escrow`
在收件人确认收货后，将处于 `Locked` 状态的托管转入 `Holdback` 状态。

此函数由 `delivery_contract::confirm_delivery` 自动调用 —— 托管不会立即被释放，而是进入一个短暂的留存窗口期，期间收件人仍可在司机领取资金之前发起纠纷。

**参数：**
- `caller: Address` - 收件人（必须签名）
- `delivery_id: u64` - 配送标识符

**权限：** 仅限收件人

**错误：**
- `Unauthorized` - 调用者不是收件人
- `InvalidState` - 托管不处于 `Locked` 状态

**事件：** `escrow_holdback_marked`

**状态变更：**
- 将托管状态设置为 `Holdback`
- 记录 `holdback_started_at` 时间戳（供 `release_expired_holdback` 使用）

**示例：**
```rust
escrow_contract.mark_holdback_escrow(&recipient, &delivery_id);
```

#### `release_holdback_escrow`
将处于 `Holdback` 状态的托管释放给司机。可由收件人在确认满意后调用，也可由管理员作为补救路径调用。

**参数：**
- `caller: Address` - 收件人或管理员
- `delivery_id: u64` - 配送标识符

**权限：** 收件人或管理员

**错误：**
- `Unauthorized` - 调用者既不是收件人也不是管理员
- `InvalidState` - 托管不处于 `Holdback` 状态
- `InsufficientFunds` - 合约余额不足

**事件：** `escrow_released`

**状态变更：**
- 将 `(amount − platform_fee)` 转账给司机（若与车队关联，则转入车队金库）
- 将 `platform_fee` 转账给管理员
- 将托管状态设置为 `Released`

**示例：**
```rust
escrow_contract.release_holdback_escrow(&recipient, &delivery_id);
```

#### `release_expired_holdback`
`release_holdback_escrow` 的无需许可（permissionless）对应函数。一旦某笔托管自 `mark_holdback_escrow` 设置 `holdback_started_at` 起，在 `Holdback` 状态停留了至少 `get_holdback_window()` 秒，**任何人**都可以调用此函数将其结算给司机。

如果没有这一应急出口，一个从不调用 `release_holdback_escrow`（也不发起纠纷）的消极收件人，可能会让司机的资金无限期滞留在 `Holdback` 状态，因为其余退出路径都需要收件人或管理员采取行动。（Issue #192）

处于 `Paused` 状态（经由 `freeze_funds` / `raise_dispute` 被冻结）的托管不受影响 —— 该函数只接受 `Holdback` 状态；被冻结的托管仍由管理员仲裁。

**参数：**
- `delivery_id: u64` - 配送标识符

**权限：** 无需许可（任何调用者均可）

**错误：**
- `InvalidState` - 托管不处于 `Holdback` 状态，或缺少 `holdback_started_at`
- `TimelockNotElapsed` - 留存窗口期尚未结束
- `InsufficientFunds` - 合约余额不足

**事件：** `holdback_expired_released`

**状态变更：**
- 与 `release_holdback_escrow` 相同：将资金转给司机，手续费转给管理员，状态设置为 `Released`

**示例：**
```rust
// 留存窗口期结束后，任何人都可以调用：
escrow_contract.release_expired_holdback(&delivery_id);
```

#### `set_holdback_window`
仅限管理员的配置项：设置在允许调用 `release_expired_holdback` 之前必须经过的留存窗口期（以秒为单位）。

该窗口期必须介于 `MIN_HOLDBACK_WINDOW_SECONDS`（86,400 秒 = 1 天）与 `MAX_HOLDBACK_WINDOW_SECONDS`（31,536,000 秒 = 1 年）之间（含边界）。最小值确保收件人有切实可行的机会，在司机能够单方面领取资金之前完成释放操作或发起纠纷；最大值则防止出现不切实际的超长释放周期。当未设置任何值时，默认值为 `DEFAULT_HOLDBACK_WINDOW_SECONDS`（259,200 秒 = 3 天）。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `new_window_seconds: u64` - 新的留存窗口期（秒），必须介于 86,400 到 31,536,000 之间（含边界）

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是存储的管理员
- `InvalidState` - `new_window_seconds` 超出 86,400–31,536,000 秒的允许范围

**事件：** `holdback_window_updated`

**状态变更：**
- 将新的留存窗口期存入实例存储
- 延长实例 TTL

**示例：**
```rust
// 设置为 5 天的留存窗口期：
escrow_contract.set_holdback_window(
    &admin_address,
    5 * 24 * 60 * 60  // 432,000 秒
);
```

#### `get_holdback_window`
返回当前配置的留存窗口期（秒）；若 `set_holdback_window` 从未设置过任何值，则回退为 `DEFAULT_HOLDBACK_WINDOW_SECONDS`（259,200 秒 = 3 天）。

**参数：** 无

**返回值：** `u64` —— 留存窗口期（秒）

**示例：**
```rust
let window: u64 = escrow_contract.get_holdback_window();
```

#### `reclaim_expired_escrow`
对已过期的托管进行无需许可的收回操作，将资金退还给原始发件人。这是针对司机从未完成配送、且收件人也从未发起纠纷的 `Locked` 托管的安全阀。

**参数：**
- `delivery_id: u64` - 配送标识符

**权限：** 无需许可 —— 任何人均可调用

**返回值：** 无

**错误：**
- `ProtocolPaused` - 协议处于暂停状态
- `DeliveryNotFound` - 该 delivery_id 不存在对应的托管
- `InvalidState` - 托管不处于 `Locked` 状态，或尚未到期，或该托管没有设置 `expires_at`
- `InsufficientFunds` - 合约的代币余额不足以覆盖退款，或记录的总锁定金额超过了合约余额

**事件：** `escrow_refunded`

**状态变更：**
- 将托管状态设置为 `Refunded`
- 减少该代币的总锁定金额
- 将全部托管金额转回给发件人

**说明：**
- 只有 `Locked` 状态的托管可以被收回。`Holdback` 状态的托管会经由 [`release_holdback_escrow`](#release_holdback_escrow) 或 [`release_expired_holdback`](#release_expired_holdback) 退出；`Paused` 状态的托管则等待管理员纠纷仲裁。
- 如需一次调用同时收回托管并取消对应的配送，请改用 `delivery_contract::reclaim_delivery_expired_escrow`。

**示例：**
```rust
// 托管过期后，任何人都可以将其收回。
escrow_contract.reclaim_expired_escrow(&delivery_id);
```

### 查询函数

#### `get_admin`
返回当前管理员地址。

**返回值：** `Address`

#### `get_token`
返回已配置的代币地址。

**返回值：** `Address`

#### `get_platform_fee`
返回当前以基点表示的平台手续费。

**返回值：** `u32`

#### `get_protocol_version`
返回协议版本号。

**返回值：** `u32`

#### `get_settlement_contract`
若已配置结算合约，则返回其地址。

**返回值：** `Option<Address>`

#### `get_pending_settlement_contract`
返回待处理（处于时间锁中）的结算合约变更（如果有的话），以便链下客户端在 3 天的时间锁窗口期内展示即将发生的付款路由变更。完整的时间锁三部曲请参见 [`set_settlement_contract`](#set_settlement_contract)、[`confirm_settlement_contract`](#confirm_settlement_contract) 以及 [`clear_settlement_contract`](#clear_settlement_contract)。当没有待处理变更时返回 `None`。

**返回值：** `Option<PendingSettlementContract>` —— `{ settlement_contract: Address, activates_at: u64 }`

#### `get_fleet_management_contract`
返回已配置的车队管理合约地址；若未设置，或已通过 `clear_fleet_management_contract` 清除，则返回 `None`。

**返回值：** `Option<Address>`

#### `get_dispute_resolution_contract`
返回已配置的纠纷解决合约地址；若未设置，则返回 `None`。

**返回值：** `Option<Address>`

#### `get_identity_contract`
返回已配置的身份/信誉合约地址；若未设置，则返回 `None`。托管合约在纠纷与结算流程中使用它来解析托管参与方的身份。

**参数：** 无

**返回值：** `Option<Address>`

#### `get_slippage_tolerance`
返回执行结算兑换时所使用的当前滑点容忍度（以基点表示，默认 500 = 5%）。

**返回值：** `u32`

#### `get_total_locked`
返回当前所有托管中锁定的 `token` 总金额。这是 `docs/MONITORING.md` 中引用的关键指标，也是 `get_untracked_balance` / `sweep_untracked_balance` 的计算依据。

**参数：**
- `token: Address` - 要查询的代币

**返回值：** `i128`

#### `get_sender_volume`
返回发件人的付款次数计数，每次为该发件人执行一次付款时递增，用于选择适用的交易量折扣梯度。对于尚无任何付款记录的发件人，返回 `0`。

**参数：**
- `sender: Address` - 发件人地址

**返回值：** `u32`

#### `get_volume_tiers`
以有序列表的形式返回已配置的交易量折扣梯度表，即 `VolumeTier { volume_threshold, discount_bps }`。如果尚未设置任何梯度，则返回一个空的 `Vec`。

**返回值：** `Vec<VolumeTier>`

#### `get_escrow`
获取完整的托管记录。

**参数：**
- `delivery_id: u64` - 配送标识符

**返回值：** `EscrowRecord`

**错误：**
- `DeliveryNotFound` - 该配送不存在对应的托管

#### `has_escrow`
在不触发 panic 的情况下，检查某次配送是否存在对应的托管记录（Issue #312）。

**参数：**
- `delivery_id: u64` - 配送标识符

**返回值：** `bool` —— 记录存在时为 `true`，否则为 `false`

**权限：** 无需授权

**说明：**
- 对于未知 ID 永远不会触发 panic —— 当调用方不确定该托管是否已创建时，可用它来保护对 `get_escrow` 的调用。
- `get_escrow` 的行为保持不变：对于缺失的记录，它仍会以 `DeliveryNotFound` 触发 panic。

#### `create_escrows_batch`
在单笔交易中创建多个托管（每批最多 100 个）。强制执行与 `create_escrow` 相同的代币与金额校验。

**参数：**
- `sender: Address` - 为所有托管提供资金的发件人
- `recipient: Address` - 配送收件人（所有托管共用）
- `token: Address` - 所有托管使用的代币；必须与协议配置的代币一致
- `escrow_list: Vec<(u64, Address, i128, Option<u64>)>` —— (delivery_id, driver, amount, fleet_id) 元组列表

**权限：** 发件人

**返回值：** `u32` —— 已创建的托管数量

**错误：**
- `InvalidToken` - 代币与协议配置的代币不一致
- `InvalidAmount` - 任意一项的金额不为正数
- `DuplicateDelivery` - 任意一个 delivery_id 已存在对应的托管
- `BatchTooLarge` - 批次大小超过 100

**事件：** `escrow_funded`（每个托管各发布一次）

> **重要 —— 集成要求：** 此函数设计为与 `delivery_contract::create_deliveries_batch` 配套使用。`escrow_list` 中传入的配送 ID 必须是先由 `create_deliveries_batch` 创建的。请在从批量配送创建中获取到配送 ID 之后再调用此函数，为每个需要托管支持的配送传入 (delivery_id, driver, amount, fleet_id) 元组。

#### `get_escrows_by_sender`
获取由某个发件人发起的所有托管配送 ID。

**参数：**
- `sender: Address` - 发件人地址

**返回值：** `Vec<u64>` —— 配送 ID 列表

#### `get_escrows_by_recipient`
获取某个收件人对应的所有托管配送 ID。

**参数：**
- `recipient: Address` - 收件人地址

**返回值：** `Vec<u64>` —— 配送 ID 列表

#### `get_escrows_by_driver`
获取指派给某个司机的所有托管配送 ID。

**参数：**
- `driver: Address` - 司机地址

**返回值：** `Vec<u64>` —— 配送 ID 列表

#### `get_escrows_page`
跨三个托管索引进行分页枚举。这是 `get_escrows_by_sender` / `get_escrows_by_recipient` / `get_escrows_by_driver` 的通用形式；这三者相当于以 `offset = 0` 且 `limit = 100` 调用此函数。

**参数：**
- `owner: Address` - 被读取索引所属的发件人、收件人或司机
- `kind: u32` - 索引选择器：`0` = 按发件人，`1` = 按收件人，`2` = 按司机
- `offset: u32` - 要返回的第一条记录的从零开始的索引值
- `limit: u32` - 要返回的最大记录数；会被悄悄限制在 `100`

**权限：** 无需授权

**返回值：** `Vec<u64>` —— 配送 ID 列表；当 `offset` 超出索引末尾时为空

**错误：** 无 —— 未知的所有者或超出范围的 `offset` 会返回空向量，而不会触发 panic

**示例：**
```rust
// 获取某个收件人托管记录的第二页，每页 25 条。
let page: Vec<u64> = escrow_contract.get_escrows_page(&recipient, &1, &25, &25);
```

#### `get_untracked_balance`
在不执行清扫操作的情况下，只读查看合约持有的、**未**被任何托管记录所对应的 `token` 数量。

未追踪余额 = 合约代币余额 − `get_total_locked`。当余额小于或等于 `total_locked` 时返回 `0`，表示没有可清扫的部分。

**参数：**
- `token: Address` - 要检查的代币

**权限：** 无需授权

**返回值：** `i128` —— 未被追踪的数量，若无未追踪部分则为 `0`

**说明：**
- 在调用 [`sweep_untracked_balance`](#sweep_untracked_balance) 之前，请使用此函数核实具体金额；同时也可用于监控合约偿付能力 —— 若该值持续非零，表明某次先前的迁移或升级导致部分资金被错误归类（Issue #188）。
- 这只是一个监控用的基础函数；它不会移动任何资金。

**示例：**
```rust
let untracked: i128 = escrow_contract.get_untracked_balance(&token_address);
```

#### `sweep_untracked_balance`
仅限管理员调用，将未被追踪的 `token` 余额清扫至某个金库钱包。转出的金额为 `合约余额 − get_total_locked`；仍被合约追踪的托管不受影响。

**参数：**
- `admin: Address` - 合约管理员；必须对该交易进行授权
- `token: Address` - 要清扫未追踪余额的代币
- `recipient: Address` - 接收所清扫资金的金库钱包

**权限：** 仅限管理员

**返回值：** `i128` —— 已清扫的金额；若合约除已追踪的托管外没有其他余额，则为 `0`（此时不会发生转账）

**错误：**
- `Unauthorized` - `admin` 不是合约管理员
- `ProtocolPaused` - 协议处于暂停状态；清扫功能不可用

**事件：** `untracked_balance_swept` —— `(token, amount_swept, recipient)`

**说明：**
- 清扫操作不可逆，请务必先通过 [`get_untracked_balance`](#get_untracked_balance) 确认具体金额。
- 返回 `0` 表示一次成功的无操作（no-op），而非错误。

**示例：**
```rust
let swept: i128 = escrow_contract.sweep_untracked_balance(
    &admin_address,
    &token_address,
    &treasury_address
);
```



---

## 配送合约

管理配送生命周期与物流元数据。

### 初始化

#### `init`
初始化配送合约。

**参数：**
- `admin: Address` - 管理员账户
- `escrow_contract: Address` - 托管合约引用

**权限：** 合约部署者

### 配送操作

#### `create_delivery`
创建一个新的配送请求。

**参数：**
- `sender: Address` - 创建配送的发件人
- `recipient: Address` - 配送收件人
- `metadata: DeliveryMetadata` - 物流详情

**权限：** 发件人

**返回值：** `DeliveryId`

**校验规则：** `origin` 与 `destination` 各自必须包含 2–256 字节。

**事件：** `delivery_created`

**状态变更：**
- 递增配送计数器
- 以 Pending 状态存储配送记录
- 设置创建时间戳

**示例：**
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
将司机指派给某次配送。

**参数：**
- `caller: Address` - 管理员，或自行接单的司机本人
- `delivery_id: DeliveryId` - 配送标识符
- `driver: Address` - 要指派的司机

**权限：** 管理员或司机（自行接单）

**错误：**
- `NotAuthorized` - 调用者既不是管理员也不是司机
- `DeliveryNotFound` - delivery_id 无效
- `InvalidState` - 配送不处于 Pending 状态
- `ProviderNotFound` - 已启用 KYC 强制校验，身份合约已配置，且该司机没有档案
- `Unauthorized` - 已启用 KYC 强制校验，且 `driver.kyc_verified` 为 `false`

**事件：** `driver_assigned`

**状态变更：**
- 将 delivery.driver 设置为指定地址
- 将状态更新为 Active

**KYC 校验门（Issue #314）：**
当 `require_kyc` 为 `true`（通过 `set_require_kyc` 设置）**且**已配置身份合约时，`assign_driver` 会跨合约调用 `identity_reputation_contract::has_driver_profile` 与 `get_driver_profile`，以确认该司机存在档案且 `kyc_verified = true`。当未配置身份合约时，该校验门会被悄悄跳过，因此尚未接入身份合约的部署即便设置了该标志位也能继续正常工作。默认值为 `false`（校验门禁用），以保留所有现有流程。

**示例：**
```rust
delivery_contract.assign_driver(
    &admin,
    &delivery_id,
    &driver
);
```

#### `set_require_kyc`
启用或禁用 `assign_driver` 上的 KYC 校验门（Issue #314）。

**参数：**
- `admin: Address` - 管理员地址
- `required: bool` - `true` 表示启用 KYC 强制校验，`false` 表示禁用

**权限：** 仅限管理员

**事件：** `require_kyc_updated`

**说明：**
- 默认值为 `false`（禁用强制校验）。在管理员明确启用之前，现有流程不受影响。
- 即使 `required` 为 `true`，只要未配置身份合约，该校验门仍会被悄悄跳过。

#### `get_require_kyc`
返回当前的 KYC 强制校验设置（Issue #314）。

**参数：** 无

**返回值：** `bool` —— 若 `assign_driver` 会强制执行 KYC 校验，则为 `true`

**权限：** 无需授权

#### `mark_in_transit`
司机将配送标记为正在运输中。

**参数：**
- `driver: Address` - 司机地址
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 仅限已指派的司机

**错误：**
- `NotAuthorized` - 调用者不是已指派的司机
- `InvalidState` - 配送不处于 Active 状态

**事件：** `DeliveryInTransit`

**状态变更：**
- 将状态更新为 InTransit
- 记录 transit_started_at 时间戳

**示例：**
```rust
delivery_contract.mark_in_transit(&driver, &delivery_id);
```

#### `confirm_delivery`
收件人确认配送成功完成。

**参数：**
- `recipient: Address` - 收件人地址
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 仅限收件人

**错误：**
- `NotAuthorized` - 调用者不是收件人
- `InvalidState` - 配送不处于 InTransit 状态
- `EscrowNotConfigured` - 未设置托管合约

**事件：** `delivery_confirmed`

**状态变更：**
- 将状态更新为 Delivered
- 记录 delivered_at 时间戳
- 调用 escrow_contract.release_escrow
- 递增司机的 deliveries_completed
- 提升司机的 reputation_score

**示例：**
```rust
delivery_contract.confirm_delivery(&recipient, &delivery_id);
```

#### `cancel_delivery`
发件人取消一次配送。

**参数：**
- `sender: Address` - 发件人地址
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 仅限发件人

**错误：**
- `NotAuthorized` - 调用者不是发件人
- `InvalidState` - 状态转换无效

**事件：** `delivery_cancelled`

**状态变更：**
- 将状态更新为 Cancelled
- 调用 escrow_contract.refund_escrow

**示例：**
```rust
delivery_contract.cancel_delivery(&sender, &delivery_id);
```

#### `raise_dispute`
记录一起纠纷并暂停对应托管。**并非面向用户的入口函数** —— 它仅由 `dispute_resolution_contract::raise_dispute` 调用，该函数会先对相关当事人进行身份验证，并创建 `DisputeCase`。

**参数：**
- `caller: Address` - 必须是已配置的 `dispute_resolution_contract`
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 仅限通过 `set_dispute_resolution_contract` 配置的纠纷解决合约（Issue #444）。

**错误：**
- `NotInitialized` - 未配置纠纷合约
- `Unauthorized` - 调用者不是已配置的纠纷合约
- `InvalidState` - 无法转换到 Disputed 状态
- `ProtocolPaused` - 托管合约报告协议处于全局暂停状态

**事件：** `delivery_disputed`

**状态变更：**
- 将状态更新为 Disputed
- 调用 escrow_contract.raise_dispute 以暂停资金

**示例：**
```rust
delivery_contract.raise_dispute(&dispute_contract_address, &delivery_id);
```

#### `reclaim_delivery_expired_escrow`
无需许可的入口函数，在单笔交易中同时收回已过期的托管**并**将配送状态转为 `Cancelled`，确保两条记录保持同步。

**参数：**
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 无需许可 —— 任何人均可调用

**返回值：** 无

**错误：**
- `DeliveryNotFound` - 该 delivery_id 不存在对应的配送
- `InvalidState` - 配送当前状态不允许合法转换到 `Cancelled`（合法起点为 `Pending`、`Active` 或 `InTransit`）
- `NotInitialized` - 尚未配置托管合约
- 以及由先被调用的 `escrow_contract::reclaim_expired_escrow` 所引发的每一种错误：`InvalidState`（托管不处于 `Locked` 状态，或尚未到期）与 `ProtocolPaused`

**事件：** `delivery_cancelled`

**状态变更：**
- 调用 `escrow_contract::reclaim_expired_escrow`，将资金退还给发件人
- 将配送状态更新为 `Cancelled`

**说明：**
- 托管相关调用会**先于**本地状态写入执行。如果该调用回滚，配送记录将保持不变，因此一次失败的收回操作永远不会导致两个合约之间失去同步。
- 之所以将 `InTransit → Cancelled` 设计为合法转换，正是为了让托管已过期的在途配送能够被清理（Issue #300）。
- 调用成功后，`get_combined_state` 会报告 `Cancelled` + `Refunded`。

**示例：**
```rust
// 任何人都可以清理一个托管已过期的在途配送。
delivery_contract.reclaim_delivery_expired_escrow(&delivery_id);
```

#### `set_escrow_contract`
将配送合约指向其应当调用的托管合约。与 `init` 时提供的托管地址不同，此地址后续可以被重新指定，这也是在不重新部署配送记录的情况下，让重新部署的托管合约被采用的方式。此调用只会提议一个新地址；在三天后并经由单独的 `confirm_escrow_contract` 调用之前，当前生效地址不会改变。

**参数：**
- `admin: Address` - 管理员地址
- `escrow_contract: Address` - 要使用的托管合约地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员

**事件：** `escrow_contract_change_proposed`；确认后会发布现有的托管更新事件。

#### `confirm_escrow_contract`
在三天审查期结束后，应用待处理的托管合约变更。

**参数：** 无

**权限：** 在提议生效时间之后，任何人均可调用

**说明：**
- 现有托管不受影响；仅未来跨合约调用所使用的地址会发生变化。
- 可通过 [`get_escrow_contract`](#get_escrow_contract) 读取当前值。

**示例：**
```rust
delivery_contract.set_escrow_contract(&admin, &escrow_address);
```

#### `validate_transition`
一个纯辅助函数，用于判断某次配送状态转换是否被协议状态机所允许。它不会移动任何状态，也不是链上入口函数 —— 导出它是为了便于链下模拟，以及供状态变更函数内部使用。

**参数：**
- `from: DeliveryStatus` - 当前状态
- `to: DeliveryStatus` - 请求的下一个状态

**返回值：** `Result<(), FaniLabError>` —— 转换合法时为 `Ok(())`，否则为 `Err(FaniLabError::InvalidState)`

**允许的转换：**

| 起始状态 | 可转换到 |
|------|----|
| `Pending` | `Active`、`Cancelled` |
| `Active` | `InTransit`、`Disputed`、`Cancelled` |
| `InTransit` | `Delivered`、`Disputed`、`Cancelled` |
| `Delivered` | `Disputed` |
| `Disputed` | `Delivered`（仅通过纠纷裁决） |
| `Disputed` | `Resolved`（纠纷裁决应用退款、付款或拆分方案） |
| `Cancelled`、`Resolved` | 无（终止状态） |

**示例：**
```rust
use delivery_contract::validate_transition;
use shared_types::DeliveryStatus;

// Ok(()) —— 该转换是被允许的。
let permitted = validate_transition(DeliveryStatus::Active, DeliveryStatus::InTransit);
```

### 查询函数

#### `get_delivery`
获取完整的配送记录。

**参数：**
- `delivery_id: DeliveryId` - 配送标识符

**返回值：** `DeliveryRecord`

**错误：**
- `DeliveryNotFound` - delivery_id 无效

#### `update_delivery_metadata`
在配送仍处于 `Pending` 状态期间，且仅由原始发件人更新其元数据。

**参数：**
- `sender: Address` - 该配送的原始发件人
- `delivery_id: DeliveryId` - 配送标识符
- `metadata: DeliveryMetadata` - 替换用的元数据负载

**权限：** 仅限发件人

**错误：**
- `Unauthorized` - 调用者不是发件人
- `InvalidState` - 配送不处于 `Pending` 状态
- `InvalidMetadata` - 替换用的元数据未通过校验，包括 `origin` 或 `destination` 短于 2 字节或长于 256 字节的情况
- `DeliveryNotFound` - 该 ID 不存在对应的配送

**事件：** `delivery_metadata_updated`

#### `get_combined_state`
返回同一配送 ID 对应的配送记录、托管记录以及一个同步标志位。

**参数：**
- `delivery_id: DeliveryId` - 配送标识符

**返回值：** `(DeliveryRecord, EscrowRecord, bool)`

**语义：**
- `true` 表示配送状态与托管状态符合协议不变量
- `false` 表示存在不一致，例如处于 `Disputed` 状态的配送对应的托管未处于暂停状态，或处于 `Cancelled` 状态的配送对应的托管未处于 `Refunded` 状态

**已同步状态对的示例：**
- `Pending` ↔ `Locked`
- `Active` ↔ `Locked`
- `InTransit` ↔ `Locked`
- `Delivered` ↔ `Holdback` 或 `Released`
- `Disputed` ↔ `Paused`
- `Resolved` ↔ `Refunded`、`Released` 或 `Split`
- `Cancelled` ↔ `Refunded`

#### `create_deliveries_batch`
在单笔交易中创建多个配送（每批最多 100 个）。

**参数：**
- `sender: Address` - 创建所有配送的发件人
- `recipient: Address` - 所有配送共用的收件人
- `metadata_list: Vec<DeliveryMetadata>` —— 每个配送各自的元数据

**权限：** 发件人

**返回值：** `Vec<DeliveryId>` —— 已创建的配送 ID 列表

**错误：**
- `BatchTooLarge` - 元数据列表超过 100 项

**事件：** `delivery_created`（每个配送各发布一次）

**状态变更：**
- 为每个配送递增配送计数器
- 以 Pending 状态存储配送记录
- 更新发件人与收件人的二级索引

> **重要 —— 集成要求：** 此函数仅创建配送记录；它**不会**创建托管。托管创建必须作为单独的操作执行，使用 `escrow_contract::create_escrows_batch`。两个操作必须按以下顺序配对执行：
>
> 1. 调用 `create_deliveries_batch` → 返回 `Vec<DeliveryId>`
> 2. 使用返回的配送 ID 以及 (driver, amount) 对，调用 `escrow_contract::create_escrows_batch`
>
> 没有对应托管的配送，会在司机指派或确认阶段失败并返回 `DeliveryNotFound` 错误。之所以存在这一顺序约束，是因为托管在引用配送 ID 之前，该 ID 必须已经存在。

#### `get_deliveries_by_sender`
获取由某个发件人发起的所有配送 ID。

**参数：**
- `sender: Address` - 发件人地址

**返回值：** `Vec<DeliveryId>` —— 配送 ID 列表

#### `get_deliveries_by_recipient`
获取发往某个特定收件人的所有配送 ID。

**参数：**
- `recipient: Address` - 收件人地址

**返回值：** `Vec<DeliveryId>` —— 配送 ID 列表

#### `get_deliveries_page`
跨三个配送索引进行分页枚举。这是 `get_deliveries_by_sender` / `get_deliveries_by_recipient` / `get_deliveries_by_driver` 的通用形式；这三者相当于以 `offset = 0` 且 `limit = 100` 调用此函数。

**参数：**
- `owner: Address` - 被读取索引所属的发件人、收件人或司机
- `kind: u32` - 索引选择器：`0` = 按发件人，`1` = 按收件人，`2` = 按司机
- `offset: u32` - 要返回的第一条记录的从零开始的索引值
- `limit: u32` - 要返回的最大记录数；会被悄悄限制在 `100`

**权限：** 无需授权

**返回值：** `Vec<DeliveryId>` —— 配送 ID 列表；当 `offset` 超出索引末尾时为空

**错误：** 无 —— 未知的所有者或超出范围的 `offset` 会返回空向量，而不会触发 panic

**示例：**
```rust
// 获取某个司机的配送记录的第二页，每页 50 条。
let page: Vec<DeliveryId> =
    delivery_contract.get_deliveries_page(&driver, &2, &50, &50);
```

#### `get_driver_profile`
获取司机的统计数据与信誉信息。

**参数：**
- `driver: Address` - 司机地址

**返回值：** `DriverProfile`

#### `get_escrow_contract`
返回本 delivery_contract 初始化时所使用的 escrow_contract 地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 合约尚未初始化

#### `get_identity_reputation_contract`
返回已配置的 identity_reputation_contract 地址（如果有的话）。

**返回值：** `Option<Address>`

---

## 纠纷解决合约

负责配送纠纷的完整生命周期 —— 证据提交、裁决结果，以及用于冻结/释放托管资金和惩罚司机信誉的跨合约调用。

### 类型

#### `DisputeStatus`
```rust
pub enum DisputeStatus {
    Open,             // 纠纷已发起，等待管理员裁决
    ResolvedRefund,   // 管理员裁决：资金退还给发件人
    ResolvedPayout,   // 管理员裁决：资金释放给司机
    Split,            // 管理员裁决：资金在双方之间拆分
}
```

#### `EvidenceEntry`
```rust
pub struct EvidenceEntry {
    pub submitter: Address,     // 提交此哈希值的一方
    pub hash:      BytesN<32>,  // 证据文档/图片的 SHA-256 哈希值
}
```

#### `DisputeCase`
```rust
pub struct DisputeCase {
    pub delivery_id:     DeliveryId,
    pub status:          DisputeStatus,
    pub raised_at:       u64,
    pub raised_by:       Address,
    pub evidence_hashes: Vec<EvidenceEntry>,  // 与提交方一同记录
    pub resolved_at:     Option<u64>,
    pub resolved_by:     Option<Address>,
}
```

### 初始化

#### `init`
初始化纠纷解决合约。

**参数：**
- `admin: Address` - 初始管理员地址
- `delivery_contract: Address` - 配送合约地址
- `escrow_contract: Address` - 托管合约地址
- `dispute_time_limit: u64` - 配送完成后允许发起纠纷的秒数（1 天到 365 天）
- `dispute_resolution_limit: u64` - 纠纷可以保持 `Open` 状态的秒数，超过后任何一方都可以调用 `force_resolve_dispute`（1 天到 365 天）

**权限：** 合约部署者

**错误：**
- `AlreadyInitialized` - 合约已经初始化过
- `InvalidState` - 其中一个纠纷窗口期超出了 1 天到 365 天的范围

### 管理员操作

#### `add_admin`
提议或确认新增一名调解员。当前管理员的第一次调用会创建一个待处理提议；必须由另一名不同的当前管理员以相同的被提名人再次调用 `add_admin` 来批准该提议。在初始引导阶段，则改由被提名的管理员调用 `accept_admin` 来确认首次新增。

**参数：**
- `caller: Address` - 当前管理员
- `new_admin: Address` - 要晋升的地址

**权限：** 现有管理员；除初始引导阶段由被提名人自行确认之外，批准必须来自两名不同的当前管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `LimitExceeded` - 管理员名册已达到 `MAX_ADMINS`（50）个条目的上限
- `InvalidState` - 同一名管理员试图批准自己提出的提议，或被提名人已经是管理员

**示例：**
```rust
dispute_contract.add_admin(&first_admin, &new_admin); // 提议
dispute_contract.add_admin(&second_admin, &new_admin); // 确认
```

#### `accept_admin`
在初始引导阶段确认首位新增的调解员。被提名人必须对该调用进行授权，且仅当原始管理员是当前唯一的管理员时，该路径才可用。

```rust
dispute_contract.add_admin(&initial_admin, &new_admin);
dispute_contract.accept_admin(&new_admin);
```

#### `remove_admin`
提议或确认移除一名调解员。必须由另一名不同的当前管理员再次调用 `remove_admin` 以确认同一次移除操作。

**参数：**
- `caller: Address` - 执行移除操作的当前管理员
- `old_admin: Address` - 要降级的地址

**权限：** 两名不同的当前管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - 目标并非管理员、将要移除的是最后一名管理员，或同一名管理员试图批准自己提出的提议

**示例：**
```rust
dispute_contract.remove_admin(&first_admin, &old_admin); // 提议
dispute_contract.remove_admin(&second_admin, &old_admin); // 确认
```

#### `set_identity_reputation_contract`
配置用于信誉惩罚的身份/信誉合约地址。

**参数：**
- `caller: Address` - 管理员地址
- `reputation_contract: Address` - 身份信誉合约地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员

#### `set_escrow_contract`
重新指定本配送合约为每一笔有托管支持的操作（资金划拨、退款、释放、纠纷）所跨合约调用的托管合约。该功能在 Issue #443 中加入 —— 此前该地址在 `init` 时就已固定，因此任何一次托管升级都会迫使该合约及其每一条配送记录一并重新部署。

**参数：**
- `admin: Address` - 管理员地址
- `escrow_contract: Address` - 新的托管合约地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员

#### `set_dispute_resolution_contract`
配置唯一有权将配送推进为 `Disputed` 状态的纠纷解决合约（Issue #444）。

**参数：**
- `admin: Address` - 管理员地址
- `dispute_contract: Address` - 纠纷解决合约地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员

#### `get_dispute_resolution_contract`
返回已配置的纠纷解决合约地址；若未设置，则返回 `None`。

#### `set_dispute_reputation_penalty`
设置当纠纷裁决有利于发件人时，对司机施加的固定信誉惩罚值。

**参数：**
- `caller: Address` - 管理员地址
- `penalty: u32` - 新的惩罚值（不得超过已配置的 `MAX_DISPUTE_REPUTATION_PENALTY`）

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - 新的惩罚值超过了已配置的上限

#### `set_dispute_reputation_reward`
设置当纠纷裁决有利于司机时授予的固定信誉奖励值（`resolve_dispute_pay_driver`）。

**参数：**
- `caller: Address` - 管理员地址
- `reward: u32` - 新的奖励值（不得超过已配置的 `MAX_DISPUTE_REPUTATION_PENALTY`）

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - 新的奖励值超过了已配置的上限

**事件：** `dispute_reward_updated` - `(caller, old_reward, reward)`

#### `set_dispute_split_penalty`
设置当纠纷被拆分裁决（`resolve_dispute_split_funds`）时，对司机施加的固定信誉惩罚值。

**参数：**
- `caller: Address` - 管理员地址
- `penalty: u32` - 新的惩罚值（不得超过已配置的 `MAX_DISPUTE_REPUTATION_PENALTY`）

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - 新的惩罚值超过了已配置的上限

**事件：** `dispute_split_penalty_updated` - `(caller, old_penalty, penalty)`

#### `set_dispute_resolution_limit`
设置纠纷自动裁决的窗口期。

**参数：**
- `caller: Address` - 管理员地址
- `new_limit: u64` - 以秒表示的新纠纷裁决限期

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - `new_limit` 超出 86400 到 31536000 秒（1 天到 365 天）的范围

#### `update_dispute_time_limit`
更新配送完成后允许发起纠纷的窗口期。

**参数：**
- `caller: Address` - 管理员地址
- `new_limit: u64` - 以秒表示的新限期

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `InvalidState` - `new_limit` 超出 86400 到 31536000 秒（1 天到 365 天）的范围

### 查询函数

#### `is_admin`
检查某个地址是否拥有管理员权限。

**参数：**
- `admin: Address` - 要查询的地址

**返回值：** `bool`

#### `get_delivery_contract`
返回已配置的配送合约地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 合约尚未初始化

#### `get_escrow_contract`
返回已配置的托管合约地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 合约尚未初始化

#### `get_identity_reputation_contract`
返回已配置的身份/信誉合约地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 未设置身份合约地址

#### `get_dispute_time_limit`
返回以秒表示的纠纷时间限期。

**返回值：** `u64`

#### `list_admins`
列出当前的纠纷解决管理员名单。

**返回值：** `Vec<Address>`

#### `get_dispute_reputation_penalty`
返回已配置的纠纷信誉惩罚值。若未设置，合约会回退到默认值 10 分。

**返回值：** `u32`

#### `get_dispute_reputation_reward`
返回已配置的、裁决支付给司机时的信誉奖励值。若未设置，合约会回退到默认值 5 分。

**返回值：** `u32`

#### `get_dispute_split_penalty`
返回已配置的、拆分裁决时对司机的信誉惩罚值。若未设置，合约会回退到默认值 5 分。

**返回值：** `u32`

#### `get_dispute_resolution_limit`
返回 `force_resolve_dispute` 所使用的强制裁决超时时长。

**返回值：** `u64`

#### `get_dispute`
按配送 ID 获取完整的纠纷记录。

**参数：**
- `delivery_id: DeliveryId` - 配送标识符

**返回值：** `DisputeCase`

**错误：**
- `DeliveryNotFound` - 该配送不存在对应的纠纷

#### `has_dispute`
在不触发 panic 的情况下，检查某次配送是否存在对应的纠纷记录（Issue #312）。

**参数：**
- `delivery_id: DeliveryId` - 配送标识符

**返回值：** `bool` —— 记录存在时为 `true`，否则为 `false`

**权限：** 无需授权

**说明：**
- 对于未知 ID 永远不会触发 panic —— 可用它来保护对 `get_dispute` 的调用。
- `get_dispute` 的行为保持不变：对于缺失的记录，它仍会以 `DeliveryNotFound` 触发 panic。

#### `get_disputes_page`
按分页 offset 枚举所有纠纷（Issue #313）。按发起时间顺序返回配送 ID；再通过 `get_dispute` 解析出每一条的完整记录。调用方可以根据 `DisputeCase.status` 进行过滤，以区分 `Open` 状态与已裁决的纠纷。

**参数：**
- `offset: u32` - 枚举索引中从零开始的起始位置
- `limit: u32` - 每次调用最多返回的 ID 数量（上限为 100）

**返回值：** `Vec<DeliveryId>`

**权限：** 无需授权

**说明：**
- 该索引只追加、从不重新排序；各分页在多次调用之间保持稳定。
- 状态过滤由调用方负责。请通过 `get_dispute` 加载每条 `DisputeCase`，并检查其 `status` 字段以找出 `Open` 条目。

#### `get_dispute_count`
返回有史以来记录的纠纷总数（单调递增）。可与 `get_disputes_page` 配合使用，在不需要哨兵调用的情况下分页遍历完整索引（Issue #313）。

**参数：** 无

**返回值：** `u32`

**权限：** 无需授权

### 纠纷生命周期

#### `raise_dispute`
针对处于活跃、在途或刚完成配送状态的配送发起纠纷。

**参数：**
- `caller: Address` - 该配送的发件人或收件人
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 配送的发件人或收件人

**错误：**
- `Unauthorized` - 调用者既不是发件人也不是收件人
- `InvalidState` - 配送处于不可发起纠纷的状态，或配送完成后的纠纷窗口期已关闭
- `DuplicateDelivery` - 该配送已存在一起纠纷

**事件：** `dispute_raised`

**状态变更：**
- 创建一条状态为 `DisputeStatus::Open` 的 `DisputeCase` 记录
- 调用 `delivery_contract.raise_dispute`，将配送转为 `Disputed` 状态
- 调用 `escrow_contract.freeze_funds`，暂停对应托管

#### `add_evidence_hash`
为一起处于打开状态的纠纷附加一个 SHA-256 证据哈希值。

**参数：**
- `caller: Address` - 提交证据的发件人、收件人或司机
- `delivery_id: DeliveryId` - 配送标识符
- `evidence_hash: BytesN<32>` - 证据文档/图片的 SHA-256 哈希值

**权限：** 该配送的发件人、收件人或司机

**错误：**
- `DeliveryNotFound` - 该配送不存在对应的纠纷
- `InvalidState` - 纠纷不处于 `Open` 状态，或该调用方已提交过完全相同的哈希值
- `Unauthorized` - 调用者不是该配送的参与方
- `LimitExceeded` - 该调用方已达到此纠纷每方 20 条证据哈希值的配额上限

**事件：** `evidence_added`

**状态变更：**
- 向 `DisputeCase.evidence_hashes` 追加 `EvidenceEntry { submitter: caller, hash: evidence_hash }`。20 条的上限是**按提交方**分别计算的，因此一方既无法耗尽另一方的配额，也无法把对方锁在外面。

#### `resolve_dispute_refund_sender`
管理员裁决：全额退款给发件人。并会对司机施加信誉惩罚。

**参数：**
- `caller: Address` - 管理员地址
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 仅限管理员

金额至少达到 1,000,000 原始代币单位的托管，需要两名不同的管理员分别批准同一项裁决。第一次调用只会记录提议裁决，不会移动资金；必须由另一名不同的管理员以相同裁决再次调用同一个裁决入口函数才能执行。较低价值的托管裁决在第一次调用时即会执行。

**错误：**
- `Unauthorized` - 调用者不是管理员
- `DeliveryNotFound` - 该配送不存在对应的纠纷
- `InvalidState` - 纠纷不处于 `Open` 状态
- `ProviderNotFound` - 该配送未指派司机

**事件：** `dispute_resolved_refund`

**状态变更：**
- 将 `DisputeCase.status` 设置为 `ResolvedRefund`
- 调用 `identity_reputation_contract.decrease_reputation`（若已配置，扣减 10 分）
- 以 `release_to_driver = false` 调用 `escrow_contract.resolve_dispute`

**示例：**
```rust
dispute_contract.resolve_dispute_refund_sender(&admin, &delivery_id);
```

#### `resolve_dispute_pay_driver`
管理员裁决：全额支付给司机。

**参数：**
- `caller: Address` - 管理员地址
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `DeliveryNotFound` - 该配送不存在对应的纠纷
- `InvalidState` - 纠纷不处于 `Open` 状态

**事件：** `dispute_resolved_payout`

**状态变更：**
- 将 `DisputeCase.status` 设置为 `ResolvedPayout`
- 以 `release_to_driver = true` 调用 `escrow_contract.resolve_dispute`
- 以已配置的 `get_dispute_reputation_reward()`（若已配置，默认 5 分）调用 `identity_reputation_contract.award_reputation`

**示例：**
```rust
dispute_contract.resolve_dispute_pay_driver(&admin, &delivery_id);
```

#### `resolve_dispute_split_funds`
管理员裁决：在发件人与司机之间拆分托管资金。

**参数：**
- `caller: Address` - 管理员地址
- `delivery_id: DeliveryId` - 配送标识符
- `sender_share_bps: u32` - 以基点表示的发件人份额（0–10,000）

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是管理员
- `DeliveryNotFound` - 该配送不存在对应的纠纷
- `InvalidState` - 纠纷不处于 `Open` 状态

**事件：** `dispute_resolved_split`

**状态变更：**
- 将 `DisputeCase.status` 设置为 `Split`
- 以指定的基点拆分比例调用 `escrow_contract.resolve_dispute_split`
- 以已配置的 `get_dispute_split_penalty()`（若已配置，默认 5 分）调用 `identity_reputation_contract.decrease_reputation`

**示例：**
```rust
dispute_contract.resolve_dispute_split_funds(
    &admin,
    &delivery_id,
    5000  // 发件人 50%，司机 50%
);
```

#### `force_resolve_dispute`
一旦已配置的裁决窗口期结束，允许该配送的任何一方强制执行默认的 50/50 拆分裁决。

**参数：**
- `caller: Address` - 发件人、收件人或已指派的司机
- `delivery_id: DeliveryId` - 配送标识符

**权限：** 该配送的任何一方；调用者必须是发件人、收件人或已指派的司机。

**错误：**
- `DeliveryNotFound` - 该配送不存在对应的纠纷
- `Unauthorized` - 调用者不是该配送的参与方
- `InvalidState` - 纠纷不处于 `Open` 状态，或裁决限期尚未结束

**事件：** `dispute_force_resolved`

**状态变更：**
- 将该纠纷标记为 `Split`
- 记录强制裁决的时间戳与裁决发起人
- 以 50/50 的默认发件人/司机拆分比例调用 `escrow_contract.resolve_dispute_split`

**示例：**
```rust
dispute_contract.force_resolve_dispute(&sender, &delivery_id);
```

---

## 车队管理合约

管理司机车队 —— 车队注册、金库配置、司机邀请，以及付款路由。

### 类型

#### `FleetId`
```rust
pub type FleetId = u64;
```

#### `DriverFleetStatus`
```rust
pub enum DriverFleetStatus {
    Pending,  // 司机已被邀请但尚未接受
    Active,   // 司机已接受邀请，是活跃车队成员
    Removed,  // 司机已从车队历史记录中被移除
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

### 初始化

#### `init`
初始化车队管理合约。

**参数：**
- `admin: Address` - 合约管理员

**权限：** 合约部署者

**错误：**
- `AlreadyInitialized` - 合约已经初始化过

**状态变更：**
- 设置协议管理员
- 将车队计数器重置为 `0`

#### `set_identity_contract`
提议用于车队注册时自动创建司机档案的身份/信誉合约。在三天审查期结束并调用 `confirm_identity_contract` 之前，当前生效地址保持不变。

**参数：**
- `admin: Address` - 管理员地址
- `identity_contract: Address` - 身份信誉合约地址

**权限：** 仅限管理员

**错误：**
- `NotInitialized` - 合约尚未初始化
- `Unauthorized` - 调用者不是存储的管理员

**待处理值：** `get_pending_identity_contract`

#### `confirm_identity_contract`
在三天审查期结束后，应用待处理的身份合约变更。

**参数：** 无

**权限：** 在提议生效时间之后，任何人均可调用

**错误：** `NoPendingContractChange`、`ContractChangeTimelockNotElapsed`

#### `set_escrow_contract`
提议用于车队暂停检查的托管合约。三天后并经由单独的 `confirm_escrow_contract` 调用，该地址才会生效。待处理地址可通过 `get_pending_escrow_contract` 获取。

#### `confirm_escrow_contract`
在三天审查期结束后，应用待处理的托管合约变更。

**参数：** 无

**权限：** 在提议生效时间之后，任何人均可调用

**错误：** `NoPendingContractChange`、`ContractChangeTimelockNotElapsed`

### 车队操作

#### `register_fleet`
注册一个新车队，返回其被分配的车队 ID。

**参数：**
- `owner: Address` - 车队所有者（必须对该交易签名）
- `treasury: Address` - 接收该车队司机付款的钱包

**权限：** 所有者（必须签名）

**返回值：** `FleetId`

**错误：**
- `NotInitialized` - 未找到车队计数器（合约尚未初始化）

**事件：** `fleet_registered`

**状态变更：**
- 递增并持久化车队计数器
- 创建并存储 `FleetProfile`
- 在已配置身份合约的情况下，为所有者调用 `identity_reputation_contract.register_driver`

#### `get_fleet`
获取某个车队存储的档案。

**参数：**
- `fleet_id: FleetId` - 车队标识符

**返回值：** `FleetProfile`

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队

#### `deactivate_fleet`
停用一个活跃车队。这是一个终止性的生命周期步骤：新的邀请会被拒绝，`get_payout_address` 会回退为司机本人的地址，直到该车队被重新激活或被替换为止。

**参数：**
- `caller: Address` - 车队所有者或协议管理员
- `fleet_id: FleetId` - 车队标识符

**权限：** 车队所有者或合约管理员

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者既不是车队所有者也不是管理员

**事件：** `fleet_deactivated`

#### `reactivate_fleet`
重新激活此前经 `deactivate_fleet` 停用的车队，恢复正常的司机邀请及经由金库路由的付款。与 identity_reputation_contract 所使用的 `suspend_driver` / `reinstate_driver` 生命周期相对应。

**参数：**
- `caller: Address` - 车队所有者或协议管理员
- `fleet_id: FleetId` - 车队标识符

**权限：** 车队所有者或合约管理员

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者既不是车队所有者也不是管理员
- `InvalidConfiguration` - 该车队已处于活跃状态

**事件：** `fleet_reactivated`

**说明：**
- 司机名册与 `total_active_drivers` 计数在停用期间会被保留；重新激活不会恢复已被移除的司机。
- 车队停用期间所创建托管的付款目标不受影响 —— 这些目标在托管创建时就已固定。

#### `admin_reassign_fleet_owner`
为被攻破的车队所有者密钥提议一次紧急重新指定。该重新指定在被提议的地址单独接受之前不会生效。

**参数：**
- `admin: Address` - 合约管理员
- `fleet_id: FleetId` - 车队标识符
- `new_owner: Address` - 替代的车队所有者

**权限：** 仅限协议管理员

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者不是管理员

**状态变更：**
- 存储待处理的新所有者，而不改变车队档案本身。
- 重新提议会替换掉待处理的目标。

**事件：** `fleet_owner_reassignment_proposed`

#### `accept_fleet_owner_reassignment`
接受一项待处理的、由管理员提议的所有者重新指定。只有被提议的那个确切地址可以接受，且必须对该调用进行授权。

**参数：**
- `new_owner: Address` - 被提议的新所有者（必须签名）
- `fleet_id: FleetId` - 车队标识符

**状态变更：**
- 将 `profile.owner` 更新为 `new_owner`
- 将 `profile.signers` 重置为 `[new_owner]`，`signature_threshold = 1`
- 清除原所有者遗留的任何待处理金库更新
- 移除该待处理的重新指定

**事件：** `fleet_owner_reassigned`

#### `admin_force_update_treasury`
紧急覆盖操作，无需等待所有者方的时间锁即可替换车队金库。此操作会绕过正常的、由所有者发起的金库变更流程，并清除任何待处理的所有者侧更新，以免其后续覆盖掉这次紧急地址。

**参数：**
- `admin: Address` - 合约管理员
- `fleet_id: FleetId` - 车队标识符
- `new_treasury: Address` - 替代的金库地址

**权限：** 仅限协议管理员

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者不是管理员

**事件：** `fleet_treasury_force_updated`

#### `update_fleet_treasury`
为某个现有车队提议一个新的金库钱包。该变更不会立即生效；只有在 `TREASURY_CHANGE_TIMELOCK_SECONDS`（3 天）结束之后，该变更才有资格生效。

**参数：**
- `owner: Address` - 车队所有者（必须签名）
- `fleet_id: FleetId` - 车队标识符
- `treasury: Address` - 被提议的新金库钱包地址

**权限：** 车队所有者

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者不是车队所有者

**事件：** `fleet_treasury_change_proposed`

#### `confirm_fleet_treasury_update`
在时间锁结束后，应用此前提议的金库变更。

**参数：**
- `fleet_id: FleetId` - 车队标识符

**错误：**
- `NoPendingTreasuryChange` - 该车队没有已提议的金库变更
- `TimelockNotElapsed` - 该提议的时间锁尚未结束
- `FleetNotFound` - 不存在该 ID 对应的车队
- `FleetInactive` - 自该变更被提议以来，该车队已被停用；已停用车队的核心配置保持冻结（Issue #467）

**事件：** `fleet_treasury_updated`

#### `get_pending_treasury_update`
返回某个车队待处理的金库变更（如果有的话）。

**参数：**
- `fleet_id: FleetId` - 车队标识符

**返回值：** `Option<PendingTreasuryChange>`

### 司机管理

#### `add_driver_to_fleet`
邀请一名司机加入车队。

**参数：**
- `caller: Address` - 已获授权的签署人或所有者
- `fleet_id: FleetId` - 车队标识符
- `driver: Address` - 要邀请的司机

**权限：** 符合该车队所配置签署规则的签署人

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `FleetInactive` - 该车队已被停用
- `Unauthorized` - 调用者不是已获授权的签署人
- `DriverAlreadyInvited` - 该司机已存在一条待处理邀请
- `DriverAlreadyActive` - 该司机已是活跃成员

**事件：** `driver_invited`

**状态变更：**
- 为 `(fleet_id, driver)` 存储 `DriverFleetStatus::Pending`

#### `cancel_invite`
在某司机的待处理邀请被接受之前将其取消。

**参数：**
- `owner: Address` - 已获授权的车队签署人
- `fleet_id: FleetId` - 车队标识符
- `driver: Address` - 被撤回邀请的司机

**权限：** 该车队的一名已获授权的签署人

**行为：** 将该邀请记录转为终止性的 `Removed` 状态（记录会被保留，而不是被删除），并延长其 TTL，与 `remove_driver_from_fleet` 保持一致。此前被取消邀请的司机可以被重新邀请。

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `InviteNotFound` - 该司机不存在待处理邀请
- `DriverAlreadyActive` - 该司机已经是车队的活跃成员

#### `accept_fleet_invite`
接受一条待处理的车队邀请。

**参数：**
- `fleet_id: FleetId` - 车队标识符
- `driver: Address` - 接受邀请的司机（必须签名）

**权限：** 司机（必须签名）

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `FleetInactive` - 自邀请发出以来，该车队已被停用
- `InviteNotFound` - 该司机不存在待处理邀请
- `DriverAlreadyActive` - 该司机已是活跃成员
- `RosterFull` - 该车队已拥有 `MAX_ROSTER_SIZE` 名活跃司机
- `DriverNotRegistered` - 接受邀请的地址在已配置的身份/信誉合约中没有 `DriverProfile`，因此永远不可能合法完成一次配送（Issue #451）。**当未配置身份合约时，该检查会被完全跳过。**

**事件：** `invite_accepted`

**状态变更：**
- 为 `(fleet_id, driver)` 设置 `DriverFleetStatus::Active`
- 递增 `FleetProfile.total_active_drivers`
- 将该司机作为已索引的名册条目追加进去

#### `remove_driver_from_fleet`
将某司机从车队中移除。车队的签署人或司机本人均可发起移除。

**参数：**
- `fleet_id: FleetId` - 车队标识符
- `caller: Address` - 车队签署人，或被移除的司机本人（必须签名）
- `driver: Address` - 要移除的司机

**权限：** 车队签署人，或司机本人

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者既不是已获授权的签署人也不是该司机本人
- `InviteNotFound` - 该司机不存在车队记录

**事件：** `driver_removed`

**状态变更：**
- 将该司机的成员状态设置为 `Removed`
- 若该司机原本是活跃状态，则递减 `FleetProfile.total_active_drivers`
- 压缩名册索引，使其保持连续

#### `get_driver_fleet_status`
返回某司机的车队成员状态；若不存在相应记录，则返回 `None`。

**参数：**
- `fleet_id: FleetId` - 车队标识符
- `driver: Address` - 司机地址

**返回值：** `Option<DriverFleetStatus>`

#### `get_fleet_roster`
返回某车队活跃司机名册的一页数据。

**参数：**
- `fleet_id: FleetId` - 车队标识符
- `offset: u32` - 开始读取的名册索引位置
- `limit: u32` - 要返回的最大条目数，被限制在 `MAX_ROSTER_PAGE_SIZE`（100）以内

**返回值：** `Vec<Address>` —— 请求的分页数据，会被限制在该车队实际活跃司机数量以内

**说明：** 名册是以逐条独立键值形式存储的，因此对大型车队进行无限制的枚举会超出 Soroban 的账本读取条目限制（Issue #442）。请以 `limit` 大小为步长迭代 `offset`，以分页遍历完整名册。

#### `configure_signers`
为车队配置签署人集合及签名阈值。

**参数：**
- `owner: Address` - 车队所有者
- `fleet_id: FleetId` - 车队标识符
- `signers: Vec<Address>` - 已获授权的签署人地址
- `threshold: u32` - 执行签署人受限操作所需的最小签名数

**权限：** 仅限车队所有者

**错误：**
- `FleetNotFound` - 不存在该 ID 对应的车队
- `Unauthorized` - 调用者不是车队所有者
- `InvalidConfiguration` - 阈值为零或超过签署人集合规模，或签署人集合超过 `MAX_SIGNERS_PER_FLEET`（20）

**事件：** `signers_configured`

#### `get_fleet_signers`
返回某车队已配置的签署人及阈值。

**参数：**
- `fleet_id: FleetId` - 车队标识符

**返回值：** `(Vec<Address>, u32)`

### 付款路由

#### `get_payout_address`
返回托管合约针对给定司机与车队，应将资金路由到的地址。

**参数：**
- `driver: Address` - 司机地址
- `fleet_id: FleetId` - 车队标识符

**返回值：** `Address` —— 若该司机是活跃成员，则为车队金库；否则为司机本人的地址

---

## 身份与信誉合约

管理链上司机与用户档案、KYC 状态以及信誉评分。

### 类型

#### `UserProfile`
在 `shared_types` 中定义一次，并在此处导入（不在本地重新声明）。
```rust
pub struct UserProfile {
    pub address:       Address,
    pub registered_at: u64,
}
```

#### `DriverProfile`
在 `shared_types` 中定义一次，并在此处导入（不在本地重新声明）。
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
    Active,     // 已注册且有资格参与
    Suspended,  // 被管理员暂停；档案仍保留以供审计
}
```

#### `DriverTier`
```rust
pub enum DriverTier {
    Bronze,  // 评分 < 50
    Silver,  // 50 ≤ 评分 < 75
    Gold,    // 评分 ≥ 75
}
```

### 初始化

#### `init`
仅使用管理员地址初始化该合约。

**参数：**
- `admin: Address` - 合约管理员

**权限：** 合约部署者

**错误：**
- `AlreadyInitialized` - 合约已经初始化过

#### `initialize`
使用管理员及对等合约地址（配送与纠纷）初始化该合约。

**参数：**
- `admin: Address` - 合约管理员（必须签名）
- `delivery_contract: Address` - 配送合约地址
- `dispute_contract: Address` - 纠纷解决合约地址

**权限：** 管理员（必须签名）

**错误：**
- `AlreadyInitialized` - 合约已经初始化过

### 管理员操作

#### `get_admin`
返回当前管理员地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 合约尚未初始化

#### `set_reputation_config`
为基于配送完成情况的信誉奖励设置评分配置。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `config: ReputationConfig` - 新的奖励配置

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是存储的管理员

**事件：** `reputation_config_updated` - `(admin, config)`

**默认值：**
- `base_points = 5`
- `heavy_cargo_points = 3`
- `fragile_points = 2`

#### `get_reputation_config`
返回已配置的信誉奖励结构。

**返回值：** `ReputationConfig`

#### `set_delivery_contract`
提议允许调用信誉更新的配送合约地址。该地址仅在三天后并经由单独的 `confirm_delivery_contract` 调用才会生效。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `delivery_contract: Address` - 配送合约地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是存储的管理员

**事件：** `delivery_contract_change_proposed`；确认后发布 `delivery_contract_updated` - `(admin, delivery_contract)`

#### `confirm_delivery_contract`
在三天审查期结束后，应用待处理的配送合约变更。

**参数：** 无

**权限：** 在提议生效时间之后，任何人均可调用

#### `set_dispute_contract`
设置有权授权信誉变更的纠纷解决合约地址。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `dispute_contract: Address` - 纠纷解决合约地址

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是存储的管理员

**事件：** `dispute_contract_updated` - `(admin, dispute_contract)`

#### `get_delivery_contract`
返回已配置的配送合约地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 合约尚未初始化

#### `get_dispute_contract`
返回已配置的纠纷合约地址。

**返回值：** `Address`

**错误：**
- `NotInitialized` - 合约尚未初始化

#### `set_authorized_contract`
授予或撤销跨合约调用授权。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `contract_addr: Address` - 要授权或取消授权的合约
- `authorized: bool` - `true` 表示授予，`false` 表示撤销

**权限：** 仅限管理员

**错误：**
- `Unauthorized` - 调用者不是存储的管理员

**事件：** `authorized_contract_updated` - `(admin, contract_addr, authorized)`

#### `is_authorized_contract`
检查某个合约地址是否被授权进行跨合约调用。

**参数：**
- `contract_addr: Address` - 要检查的合约地址

**返回值：** `bool`

#### `update_driver_kyc_status`
更新某司机的 KYC 验证状态。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `driver: Address` - 要更新 KYC 状态的司机
- `kyc_verified: bool` - 新的 KYC 验证状态

**权限：** 仅限管理员

**错误：**
- `NotInitialized` - 合约尚未初始化
- `Unauthorized` - 调用者不是存储的管理员
- `ProviderNotFound` - 司机档案不存在

**事件：** `kyc_status_updated`

**示例：**
```rust
identity_contract.update_driver_kyc_status(&admin, &driver, &true);
```

#### `suspend_driver`
暂停一名已注册司机。将 `DriverProfile.status` 设置为 `DriverStatus::Suspended`。

档案记录**永远不会被删除** —— 所有历史记录（信誉评分、已完成配送数、KYC 状态）都会被保留。这可以防止被暂停的司机再次调用 `register_driver` 来获得一份全新的档案，因为该函数是幂等的，会原样返回已存在的档案。

> **说明：** 在 `assign_driver` 中根据司机暂停状态进行限制，是 `delivery_contract` 中刻意安排的一项后续任务，不在此范围内。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `driver: Address` - 要暂停的司机

**权限：** 仅限管理员

**错误：**
- `NotInitialized` - 合约尚未初始化
- `Unauthorized` - 调用者不是存储的管理员
- `ProviderNotFound` - 司机档案不存在
- `InvalidState` - 该司机已经被暂停

**事件：** `driver_suspended`

**状态变更：**
- 将 `DriverProfile.status` 设置为 `DriverStatus::Suspended`
- 档案的其他字段保持不变

**示例：**
```rust
identity_contract.suspend_driver(&admin, &driver);
```

#### `reinstate_driver`
恢复一名此前被暂停的司机。将 `DriverProfile.status` 设回 `DriverStatus::Active`。所有累积的信誉与配送历史都会被保留。

**参数：**
- `admin: Address` - 管理员地址（必须签名）
- `driver: Address` - 要恢复的司机

**权限：** 仅限管理员

**错误：**
- `NotInitialized` - 合约尚未初始化
- `Unauthorized` - 调用者不是存储的管理员
- `ProviderNotFound` - 司机档案不存在
- `InvalidState` - 该司机已经处于活跃状态（未被暂停）

**事件：** `driver_reinstated`

**状态变更：**
- 将 `DriverProfile.status` 设置为 `DriverStatus::Active`

**示例：**
```rust
identity_contract.reinstate_driver(&admin, &driver);
```

#### `is_driver_suspended`
检查某司机的档案当前是否处于被暂停状态。

**参数：**
- `driver: Address` - 司机地址

**返回值：** `bool` —— 若档案存在且状态为 `DriverStatus::Suspended`，则为 `true`，否则为 `false`

**示例：**
```rust
let suspended: bool = identity_contract.is_driver_suspended(&driver);
```

### 档案管理

#### `register_driver`
注册一份新的司机档案，初始信誉评分为 50。幂等：如果该地址已存在档案，则原样返回已存在的档案（不触发事件，不改变状态），与 `register_user` 的行为一致。这意味着被暂停的司机无法通过重新注册来重置分数，跨合约调用方也无需为了避免 `AlreadyInitialized` panic 而做防御性预检查。

**参数：**
- `driver: Address` - 司机地址（必须签名）

**权限：** 司机（必须签名）

**返回值：** `DriverProfile` —— 新创建的档案，或已存在的档案

**事件：** `driver_registered`（仅首次注册时触发）

**状态变更：**
- 创建 `DriverProfile`，`reputation_score = 50`、`deliveries_completed = 0`、`kyc_verified = false`

**示例：**
```rust
identity_contract.register_driver(&driver);
```

#### `register_user`
注册一份新的用户（发件人/收件人）档案。幂等：如果该地址已存在档案，则原样返回已存在的档案。

**参数：**
- `user: Address` - 用户地址（必须签名）

**权限：** 用户（必须签名）

**返回值：** `UserProfile` —— 新创建的档案，或已存在的档案

**事件：** `user_registered`（仅首次注册时触发）

#### `get_driver_profile`
获取某司机的档案。

**参数：**
- `driver: Address` - 司机地址

**返回值：** `DriverProfile`

**错误：**
- `ProviderNotFound` - 司机档案不存在

#### `get_user_profile`
获取某用户的档案。

**参数：**
- `user: Address` - 用户地址

**返回值：** `UserProfile`

**错误：**
- `ProviderNotFound` - 用户档案不存在

#### `has_user_profile`
检查某用户档案是否存在。

**参数：**
- `user: Address` - 用户地址

**返回值：** `bool`

#### `has_driver_profile`
检查某司机档案是否已经存在。

**参数：**
- `driver: Address` - 司机地址

**返回值：** `bool`

### 信誉管理

#### `increase_reputation`
在成功完成一次配送后，提升某司机的信誉评分。

**参数：**
- `caller: Address` - 必须是配送合约或纠纷合约
- `driver: Address` - 要更新评分的司机
- `delivery_id: u64` - 配送标识符（用于事件发布）
- `weight_grams: u32` - 货物重量（单位：克）（超过 5,000 克会增加额外分数）
- `fragile: bool` - 货物是否易碎（会增加额外分数）

**权限：** 仅限配送合约或纠纷合约

**错误：**
- `NotInitialized` - 合约地址未配置
- `Unauthorized` - 调用者不是已获授权的合约
- `ProviderNotFound` - 司机档案不存在
- `InvalidState` - 司机已被暂停（信誉评分在恢复之前被冻结）

**事件：** `reputation_increased`

**状态变更：**
- 增加基础 5 分 + 重货（超过 5,000 克）额外 3 分 + 易碎货物额外 2 分
- 将 `reputation_score` 上限设为 100
- 递增 `deliveries_completed`
- 在司机被暂停期间会以 `InvalidState` 拒绝

**示例：**
```rust
identity_contract.increase_reputation(
    &delivery_contract,
    &driver,
    1u64,      // delivery_id
    6000u32,   // weight_grams（会增加额外分数）
    true       // fragile（会增加额外分数）
);
```

#### `decrease_reputation`
在纠纷裁决有利于发件人之后，降低某司机的信誉评分。

**参数：**
- `caller: Address` - 必须是配送合约或纠纷合约
- `driver: Address` - 要被扣分的司机
- `points: u32` - 要扣除的信誉分数

**权限：** 仅限配送合约或纠纷合约

**错误：**
- `NotInitialized` - 合约地址未配置
- `Unauthorized` - 调用者不是已获授权的合约
- `ProviderNotFound` - 司机档案不存在

**事件：** `reputation_decreased`

**状态变更：**
- 将 `reputation_score` 减少 `points`，并以饱和减法将下限设为 0
- 刻意**不**受司机暂停状态限制 —— 惩罚必须在司机被暂停期间依然生效（只有信誉的_提升_会在暂停期间被冻结）

**示例：**
```rust
identity_contract.decrease_reputation(
    &dispute_contract,
    &driver,
    10u32  // 扣除 10 分
);
```

#### `award_reputation`
为司机增加一笔固定的信誉奖励 —— 用于纠纷裁决有利于司机的情形。与 `increase_reputation` 不同，此函数**不会**根据货物属性推导分数，也**不会**递增 `deliveries_completed`（一次纠纷裁决并非一次配送完成，如果之后该配送又被确认完成，将该裁决计为一次完成会造成重复计数）。

**参数：**
- `caller: Address` - 必须是配送合约或纠纷合约
- `driver: Address` - 要被加分的司机
- `points: u32` - 要增加的信誉分数

**权限：** 仅限配送合约或纠纷合约

**错误：**
- `Unauthorized` - 调用者不是已获授权的合约
- `ProviderNotFound` - 司机档案不存在
- `InvalidState` - 司机已被暂停（信誉评分在恢复之前被冻结）

**事件：** `reputation_awarded`

**状态变更：**
- 将 `reputation_score` 增加 `points`，上限为 100
- `deliveries_completed` 保持不变
- 在司机被暂停期间会以 `InvalidState` 拒绝

**示例：**
```rust
identity_contract.award_reputation(
    &dispute_contract,
    &driver,
    5u32  // 固定的纠纷奖励
);
```

### 等级与资格

#### `get_driver_tier`
根据司机当前的信誉评分，返回其所处的等级。

| 分数区间 | 等级   |
|-------------|--------|
| 0 – 49      | Bronze |
| 50 – 74     | Silver |
| 75 – 100    | Gold   |

**参数：**
- `driver: Address` - 司机地址

**返回值：** `DriverTier`

**错误：**
- `ProviderNotFound` - 司机档案不存在

#### `is_eligible_for_enterprise`
检查某司机的信誉评分是否达到企业级门槛（≥ 75）。

**参数：**
- `driver: Address` - 司机地址

**返回值：** `bool`

**错误：**
- `ProviderNotFound` - 司机档案不存在

---

## 结算合约

处理托管释放期间的跨境货币兑换，使司机能够通过管理员配置的兑换路由器，以其偏好的资产收款。所配置的路由器必须实现 `swap_exact_tokens_for_tokens`，接受 `(caller, from_token, to_token, recipient, amount, min_amount_out)` 参数，并返回实际的 `amount_out`。它必须消耗被批准的来源资产数量，并将输出直接发送给 `recipient`。托管合约会在发起兑换调用之前，立即为结算合约注入资金。兑换必须在给定的截止时间之前执行，该截止时间被限制在当前账本时间戳之后最多 300 秒内。

### 初始化

#### `init`
初始化结算合约。

**参数：**
- `admin: Address` - 合约管理员（必须签名）

**权限：** 管理员（必须签名）

### 查询函数

#### `set_swap_router`
配置受信任的兑换路由器。

**参数：**
- `admin: Address` - 合约管理员（必须签名）
- `router: Address` - 实现上述兑换接口的路由器

**权限：** 管理员（必须签名）

#### `get_swap_router`
返回已配置的兑换路由器（如果已设置的话）。

**返回值：** `Option<Address>`

#### `get_driver_preference`
返回司机偏好的收款资产（如果已设置的话）。

**参数：**
- `_driver: Address` - 司机地址

**返回值：** `Option<Address>`

### 结算操作

#### `execute_settlement_swap`
执行一次资产兑换，并将输出转给收款人。

设计目的是与 Stellar DEX 或某个流动性池集成，在将至少 `min_amount_out` 划拨给 `recipient` 之前，把 `from_token` 兑换为 `to_token`。

**参数：**
- `caller: Address` - 已获授权的调用者（必须签名）
- `from_token: Address` - 来源代币合约地址
- `to_token: Address` - 目标代币合约地址
- `recipient: Address` - 接收兑换所得资金的地址
- `amount: i128` - 要兑换的 `from_token` 数量
- `min_amount_out: i128` - 可接受的最小输出（滑点保护）
- `deadline: u64` - 超过该 Unix 时间戳后必须拒绝此次兑换；不得晚于当前账本时间戳之后 300 秒

**权限：** 调用者（必须签名）

**错误：**
- `SwapRouterNotConfigured` - 未配置任何路由器。
- `InvalidSwapParameters` - 金额、代币对或最小输出无效。
- `InsufficientSwapBalance` - 结算合约未持有所请求的输入资产。
- `SwapOutputBelowMinimum` - 路由器输出低于 `min_amount_out`。
- `SwapInputNotConsumed` - 路由器未按确切的已批准输入数量进行消耗。
- `InvalidSwapDeadline` - 截止时间已过期，或超出了 300 秒的窗口限制。

**返回值：** `()`

#### `get_driver_fleet_status`
获取司机在某车队中的状态。

**参数：**
- `fleet_id: FleetId` - 车队标识符
- `driver: Address` - 司机地址

**返回值：** `Option<DriverFleetStatus>` —— Pending、Active 或 None

### 枚举

#### `get_fleet_roster`
获取某车队司机的一页数据（包含待处理与活跃状态）。

**参数：**
- `fleet_id: FleetId` - 车队标识符
- `offset: u32` - 开始读取的名册索引位置
- `limit: u32` - 要返回的最大条目数，被限制在 `MAX_ROSTER_PAGE_SIZE`（100）以内

**返回值：** `Vec<Address>` —— 请求分页对应的司机地址列表

---

## 共享类型

### 枚举

#### `DeliveryStatus`
```rust
pub enum DeliveryStatus {
    Pending,    // 已创建，等待司机
    Active,     // 已指派司机
    InTransit,  // 司机已确认取货
    Delivered,  // 收件人已确认
    Disputed,   // 处于纠纷解决中
    Cancelled,  // 已被发件人取消
    Resolved,   // 纠纷裁决结果已应用到托管
}
```

**合法转换：**
- Pending → Active、Cancelled
- Active → InTransit、Disputed、Cancelled
- InTransit → Delivered、Disputed、Cancelled
- Delivered → Disputed
- Disputed → Delivered（经由纠纷裁决）、Resolved（经由退款、付款或拆分）
- Cancelled、Resolved →（终止状态）

#### `EscrowState`
```rust
pub enum EscrowState {
    Locked,    // 资金已锁定，等待释放/退款
    Released,  // 资金已支付给司机
    Refunded,  // 资金已退还给发件人
    Paused,    // 因纠纷而被冻结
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

### 结构体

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

`CargoDescriptor::has_valid_weight()` 接受从 1 克到 1,000,000 克（1,000 千克）之间（含边界）的重量；配送元数据校验也使用同一方法。

#### `DriverProfile`
```rust
pub struct DriverProfile {
    pub address: Address,
    pub deliveries_completed: u32,
    pub reputation_score: u32,
    pub registered_at: u64,
    pub kyc_verified: bool,
    pub status: DriverStatus,       // Active 或 Suspended
}
```

### 错误

#### `FaniLabError`
```rust
pub enum FaniLabError {
    Unauthorized = 1,           // 对此操作未获授权
    AlreadyInitialized = 2,     // 合约已经初始化过
    NotInitialized = 3,         // 合约尚未初始化
    DeliveryNotFound = 4,       // 配送 ID 无效
    InvalidState = 5,           // 状态转换无效
    InsufficientFunds = 6,      // 余额过低
    DuplicateDelivery = 8,      // 配送 ID 已存在
    ProviderNotFound = 9,       // 未找到司机
    ProtocolPaused = 11,        // 协议已暂停，资金转移被停止
    LimitExceeded = 12,         // 某个有边界的集合已达到其最大长度
    TimelockNotElapsed = 13,    // 某个受时间锁限制的操作被过早尝试执行
}
```

### 事件

所有事件均定义在 `shared_types::events` 中：

- `delivery_created` - 新配送已创建
- `escrow_funded` - 资金已锁定在托管中
- `driver_assigned` - 司机已被指派给配送
- `delivery_confirmed` - 收件人已确认配送
- `escrow_released` - 资金已释放给司机
- `delivery_disputed` - 纠纷已发起
- `escrow_refunded` - 资金已退还给发件人
- `dispute_resolved` - 纠纷已由管理员裁决

---

## 错误处理

所有可能失败的合约函数都会通过 `panic_with_error!` 宏返回 Soroban 错误。

**错误处理最佳实践：**
1. 检查返回状态码
2. 从 `Status` 对象中解析错误判别值
3. 与错误枚举值进行匹配
4. 针对网络故障实现重试逻辑
5. 记录所有错误以便调试

### 按合约划分的错误代码

一个原始的 Soroban 错误（`Error(Contract, #N)`）只携带一个数字代码 —— 该代码的含义取决于是哪个合约抛出的。每个合约都从 `1` 开始定义自己的 `#[contracterror]` 枚举，因此同一个数字在不同合约中代表不同的含义。

整个工作区中每一个错误变体的完整权威对照表 —— 按所属合约标注，方便处理多合约调用链错误的集成方在一处查阅任意 `(contract, code)` 组合 —— 位于 **[`docs/ERROR_CODES.md`](./ERROR_CODES.md)**。该文件是唯一的权威来源；当错误变体发生变化时，请更新该文件，而不是本节内容。

---

## 速率限制与约束

### Soroban 限制
- 最大合约大小：64 KB（WASM）
- 单次调用的最大 CPU 指令数：可配置
- 最大内存：40 MB
- 最大存储条目大小：64 KB
- 单次调用的最大账本条目数：256

### FaniLab 约束
- 平台手续费：0% - 10%（10,000 基点）
- 配送 ID：u64（最大 180 亿亿）
- 字符串字段：受存储条目大小限制
- TTL：518,400 个账本（约为默认的 30 天）

---

## SDK 与客户端库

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

**API 版本**：1.0.0
**最后更新**：2026 年 1 月
**Soroban SDK**：27.0.0
