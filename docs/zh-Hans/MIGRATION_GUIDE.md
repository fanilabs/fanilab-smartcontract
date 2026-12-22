# 合约迁移指南

> **范围：** 本指南涵盖**状态迁移**——即当合约升级改变了数据结构时，转换链上存储数据的
> 过程。本指南不涉及部署新 WASM 二进制文件的机械性流程；那部分内容在
> [升级指南](../UPGRADE_GUIDE.md)中处理。
>
> **相关文档：** [UPGRADE_GUIDE.md](../UPGRADE_GUIDE.md)——在状态迁移之前或伴随状态迁移
> 进行的部署步骤（构建、部署、测试、回滚流程）。在执行破坏性升级时，请同时阅读这两份文
> 档。

## 概述

升级 Soroban 合约时，你可能需要转换现有状态以匹配新的数据结构。本指南提供了安全执行此
类迁移的经过测试的模式。

> **关于 `migrate_to_v2` 的说明：** 本指南中展示的 `migrate_to_v2` 函数模式是**展望性
> 的**。本仓库中目前没有任何生产合约实现它或调用 `update_current_contract_wasm`。实现
> 迁移工具链的工作在 issue [#81](https://github.com/fanilabs/fanilab-smartcontract/issues/81)
> 中跟踪。下面的模式记录了预期的设计，以便在该工作落地时能够被正确实现。

## 迁移模式

合约迁移的基本模式包含三个步骤：

1. **读取旧状态**，从持久化存储或实例存储中读取
2. **转换为新格式**，使用你的迁移逻辑
3. **保存新状态**，写回存储

## 示例：迁移协议配置

### 场景

你正在升级你的托管合约，需要向 `ProtocolConfig` 结构体添加一个新字段
`max_escrow_amount`。现有合约使用的是没有该字段的旧格式。

### 迁移函数

```rust
pub fn migrate_to_v2(env: Env) {
    let admin = get_admin(&env);
    admin.require_auth();

    // Read old configuration
    let old_config: ProtocolConfig = env
        .storage()
        .instance()
        .get(&StorageKey::ProtocolConfig)
        .expect("Config not found");

    // Transform to new format with default for new field
    let new_config = ProtocolConfigV2 {
        token: old_config.token,
        platform_fee_bps: old_config.platform_fee_bps,
        protocol_version: 2,
        slippage_tolerance_bps: old_config.slippage_tolerance_bps,
        max_escrow_amount: 1_000_000_000_000, // Default max 1B
    };

    // Save new configuration
    env.storage()
        .instance()
        .set(&StorageKey::ProtocolConfigV2, &new_config);

    env.events().publish(
        (Symbol::new(&env, "ProtocolMigrated"),),
        (admin, 2u32),
    );
}
```

### 迁移测试

始终包含一个执行以下操作的测试：
1. 预置旧格式的状态
2. 调用迁移函数
3. 断言新格式已被正确填充且没有数据丢失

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

    // Set up old state
    client.init(&admin, &token, &250);

    let original_fee = client.get_platform_fee();
    let original_slippage = client.get_slippage_tolerance();

    // Simulate migration
    client.migrate_to_v2(&admin);

    // Verify state is preserved
    assert_eq!(client.get_platform_fee_v2(), original_fee);
    assert_eq!(client.get_slippage_tolerance_v2(), original_slippage);
    assert_eq!(client.get_protocol_version(), 2);
}
```

## 最佳实践

1. **始终要求管理员授权**——迁移操作应要求管理员签名，以防止未经授权的状态变更
2. **包含迁移版本号**——跟踪合约所处的迁移版本，以应对多次升级
3. **发出迁移事件**——记录迁移发生的时间，便于可观测性
4. **测试数据保留**——验证转换过程中没有数据丢失
5. **提供回滚计划**——记录如果迁移失败应如何恢复
6. **向后兼容的读取**——如有需要，在过渡期间支持同时读取旧格式和新格式

## 常见模式

### 多步骤迁移

对于涉及多个实体的复杂迁移：

```rust
pub fn migrate_to_v2_batch(env: Env) {
    let admin = get_admin(&env);
    admin.require_auth();

    // Migrate global config
    migrate_protocol_config(&env);

    // Migrate all delivery records
    for delivery_id in get_all_delivery_ids(&env) {
        migrate_delivery_record(&env, delivery_id);
    }

    // Mark migration as complete
    env.storage()
        .instance()
        .set(&DataKey::MigrationVersion, &2u32);
}
```

### 渐进式迁移

对于非常庞大的状态，可以考虑分阶段迁移：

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

    // Save progress
    env.storage()
        .instance()
        .set(&DataKey::MigrationProgress, &end_index);
}
```

## 测试检查清单

- [ ] 迁移函数要求授权
- [ ] 正确读取旧状态
- [ ] 正确转换新状态
- [ ] 正确保存新状态
- [ ] 转换过程中没有数据丢失
- [ ] 已发出迁移事件
- [ ] 版本字段已更新
- [ ] 后续操作使用新格式
- [ ] 回滚流程已记录

## 部署步骤

1. **部署包含迁移函数的新合约代码**
2. **通过管理员授权的交易运行迁移**
3. **通过读取关键值验证状态**
4. **对线上状态运行完整测试套件**
5. **监控事件**，留意任何问题
6. **保留旧代码**，以备回滚需要

## 恢复流程

如果迁移失败或需要回滚：

1. **暂停协议**，以阻止新交易
2. **部署先前版本的合约**（如果可行）
3. **从备份恢复**，如果状态已损坏
4. **记录事件经过**，用于事后分析
5. **为下一次尝试设计改进的迁移方案**

---

**最后更新**：2026 年 7 月
