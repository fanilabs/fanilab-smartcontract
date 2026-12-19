# 性能优化指南

## 概述

本指南介绍 FaniLab 智能合约在 Stellar Soroban 上的性能优化。

## Soroban 资源模型

### 被追踪的资源
1. **CPU 指令（CPU Instructions）**：计算成本
2. **内存（Memory）**：执行期间的 RAM 用量
3. **存储（Storage）**：账本条目的读取/写入
4. **事件（Events）**：事件发出的开销

### 限制
- 最大合约大小：64 KB（WASM）
- 每次调用的最大指令数：可配置
- 最大内存：40 MB
- 每笔交易的最大账本条目数：256

## 优化策略

### 1. 最小化存储操作

**反面示例**：
```rust
for i in 0..100 {
    env.storage().persistent().set(&i, &value);
}
```

**正面示例**：
```rust
let batch: Vec<Value> = collect_values();
env.storage().persistent().set(&key, &batch);
```

### 2. 使用合适的存储类型

- **Instance**：合约配置、管理员
- **Persistent**：用户数据、配送记录
- **Temporary**：会话数据（当前未使用）

### 3. 优化数据结构

**优化前**：
```rust
pub struct DeliveryRecord {
    pub field1: String,
    pub field2: String,
    pub field3: String,
    // Many strings = large storage
}
```

**优化后**：
```rust
pub struct DeliveryRecord {
    pub field1: Symbol,  // Smaller than String
    pub field2: u64,     // Compact integers
    // Only essential fields
}
```

### 4. 批量操作

将相关操作分组：
```rust
pub fn batch_create_deliveries(env: Env, deliveries: Vec<DeliveryMetadata>) {
    for metadata in deliveries {
        // Process in single transaction
    }
}
```

### 5. 延迟加载

不要加载不必要的数据：
```rust
// Only fetch what you need
pub fn get_delivery_status(env: Env, id: DeliveryId) -> DeliveryStatus {
    let record: DeliveryRecord = env.storage().persistent().get(&id)?;
    record.status  // Don't return full record
}
```

## Gas 分析

### 度量函数成本

```bash
# Deploy to testnet
stellar contract deploy --wasm contract.wasm --network testnet

# Invoke with fee tracking
stellar contract invoke \
  --id $CONTRACT_ID \
  --network testnet \
  --fee 1000000 \
  -- function_name

# Check transaction for actual fee used
```

### 基准测试

`Env::cpu_instructions()` 示例在 Soroban SDK 27 中已不再有效；测试宿主通过 `env.cost_estimate()` 暴露成本与预算控制，而不是通过直接的 `cpu_instructions()` 方法。请使用宿主预算 API 来调节资源上限，并在部署后比较实际手续费或宿主预算输出，而不是去断言一个并不存在的逐次调用指令计数器。

```rust
#[test]
fn benchmark_create_delivery() {
    let env = Env::default();

    // SDK 27 exposes cost-budget controls here rather than a direct
    // `cpu_instructions()` accessor.
    env.cost_estimate().disable_resource_limits();
    env.cost_estimate()
        .budget()
        .reset_limits(1_000_000_000, 1_000_000_000);

    // Invoke the contract under test and record the resulting fee or host
    // output for a before/after comparison.
    // let result = contract.create_delivery(...);
    // println!("resource budget reset for benchmark run");
}
```

对于生产环境的性能分析，请优先使用上文已经描述的链上度量流程：部署到测试网，在开启手续费追踪的情况下调用函数，并比较交易所消耗的资源，而不是依赖一个已被移除的测试内 API。

## 合约体积优化

### 1. 移除无用代码

```bash
# Check for unused code
cargo +nightly udeps
```

### 2. 优化构建

```toml
[profile.release]
opt-level = "z"          # Optimize for size
lto = true               # Link-time optimization
codegen-units = 1        # Better optimization
strip = "symbols"        # Remove debug symbols
```

### 3. WASM 优化

```bash
# Use wasm-opt
wasm-opt -Oz input.wasm -o output.wasm

# Verify size reduction
ls -lh *.wasm
```

## 内存优化

### 1. 避免大型向量

```rust
// Avoid unbounded collections
pub fn process_all_deliveries(env: Env) {
    // Bad: Loads everything into memory
    let all: Vec<Delivery> = load_all(&env);
}

// Better: Process in chunks
pub fn process_delivery_batch(env: Env, start: u64, limit: u32) {
    for id in start..(start + limit as u64) {
        process_delivery(&env, id);
    }
}
```

### 2. 复用分配

```rust
// Reuse vec instead of creating new ones
let mut buffer = Vec::new();
for item in items {
    buffer.clear();
    buffer.push(item);
    process(&buffer);
}
```

## 跨合约调用优化

### 1. 最小化调用次数

```rust
// Bad: Multiple calls
let escrow1 = escrow.get_escrow(&id1);
let escrow2 = escrow.get_escrow(&id2);
let escrow3 = escrow.get_escrow(&id3);

// Better: Batch query (if supported)
let escrows = escrow.get_escrow_batch(&[id1, id2, id3]);
```

### 2. 缓存结果

```rust
// Cache frequently accessed external data
let escrow_address = get_cached_escrow_address(&env);
```

## TTL 优化

### 明智地延长 TTL

```rust
// Don't extend on every read
if needs_extension(&env, &key) {
    env.storage().persistent().extend_ttl(&key, threshold, extend_to);
}

fn needs_extension(env: &Env, key: &StorageKey) -> bool {
    let ttl = env.storage().persistent().get_ttl(key);
    ttl < THRESHOLD
}
```

## 事件优化

### 1. 紧凑事件

```rust
// Instead of full records, emit IDs
env.events().publish(
    (Symbol::new(&env, "delivery_created"),),
    delivery_id  // Just the ID, not entire record
);
```

### 2. 批量事件

```rust
// Single event for batch operation
env.events().publish(
    (Symbol::new(&env, "deliveries_processed"),),
    (start_id, end_id, count)
);
```

## 性能测试

### 负载测试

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

### 压力测试

```rust
#[test]
fn stress_test_concurrent_operations() {
    // Test with many simultaneous deliveries
    // Test with large amounts
    // Test with rapid state transitions
}
```

## 性能监控

### 关键指标
- 每个函数的平均指令数
- 峰值内存用量
- 存储增长速率
- 跨合约调用延迟

### 告警
- 单个函数使用超过 1 亿条指令
- 单个存储条目超过 32 KB
- 内存尖峰超过 10 MB

## 最佳实践

1. **先做度量（Profile First）**：优化之前先测量
2. **优化热点路径（Optimize Hot Paths）**：聚焦于被频繁调用的函数
3. **验证影响（Test Impact）**：确认优化确实有效
4. **记录取舍（Document Tradeoffs）**：注明可读性与性能之间的权衡
5. **定期基准测试（Benchmark Regularly）**：持续跟踪性能随时间的变化

## 常见陷阱

### ❌ 避免
- 无界循环
- 深度递归
- 大型字符串拼接
- 过度克隆
- 不必要的存储读取

### ✅ 推荐
- 有界的迭代
- 迭代式解法
- 预分配缓冲区
- 按引用传递
- 缓存取值

## 性能检查清单

- [ ] 合约体积 < 60 KB
- [ ] 没有无界循环
- [ ] 存储操作已最小化
- [ ] TTL 管理高效
- [ ] 事件保持紧凑
- [ ] 跨合约调用已优化
- [ ] 内存用量已分析
- [ ] 已用真实数据完成负载测试

---

**最后更新**：2026 年 1 月
