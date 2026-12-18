# 测试指南

FaniLab 智能合约的综合测试指南。

## 概述

FaniLab 采用多层次的测试方法：
1. **单元测试** - 隔离地测试单个函数
2. **集成测试** - 测试合约之间的交互
3. **基于属性的测试** - 测试不变量与边界情况
4. **模糊测试** - 发现意料之外的行为
5. **Gas 用量分析** - 优化资源使用

## 运行测试

### 快速测试
```bash
cargo test
```

### 详细输出
```bash
cargo test -- --nocapture
```

### 测试单个合约
```bash
cargo test -p escrow_contract
cargo test -p delivery_contract
```

### 测试单个用例
```bash
cargo test test_name
```

## 单元测试

### 测试结构
```rust
#[cfg(test)]
mod test {
    use super::*;
    
    #[test]
    fn test_function_name() {
        // Setup
        let env = Env::default();
        
        // Execute
        let result = function_under_test();
        
        // Assert
        assert_eq!(result, expected);
    }
}
```

### 示例：escrow 测试
```rust
#[test]
fn test_create_and_release_escrow() {
    let env = Env::default();
    let contract = EscrowContractClient::new(&env, &contract_id);
    
    // Initialize
    contract.init(&admin, &token, &250);
    
    // Create escrow
    contract.create_escrow(&sender, &recipient, &driver, &1, &token, &1000);
    
    // Release
    contract.release_escrow(&recipient, &1);
    
    // Verify
    let escrow = contract.get_escrow(&1);
    assert_eq!(escrow.status, EscrowState::Released);
}
```

## 覆盖率

### 安装覆盖率工具
```bash
cargo install cargo-tarpaulin
```

### 生成覆盖率报告
```bash
cargo tarpaulin --out Html --output-dir coverage
```

### 查看报告
```bash
# Open coverage/index.html in browser
```

### 覆盖率目标
- **整体**：> 80%
- **关键路径**：100%
- **错误处理**：> 90%

## 集成测试

针对跨合约交互的测试。

### 测试文件结构
```
tests/
  ├── integration_tests/
  │   ├── delivery_escrow_flow.rs
  │   ├── dispute_resolution.rs
  │   └── settlement_integration.rs
```

### 示例
```rust
#[test]
fn test_full_delivery_flow() {
    let env = Env::default();
    
    // Deploy contracts
    let escrow = deploy_escrow(&env);
    let delivery = deploy_delivery(&env);
    
    // Create delivery
    let delivery_id = delivery.create_delivery(...);
    
    // Fund escrow
    escrow.create_escrow(..., delivery_id, ...);
    
    // Assign driver
    delivery.assign_driver(..., delivery_id, ...);
    
    // Complete delivery
    delivery.confirm_delivery(..., delivery_id);
    
    // Verify escrow released
    let escrow_rec = escrow.get_escrow(&delivery_id);
    assert_eq!(escrow_rec.status, EscrowState::Released);
}
```

## 安全测试

### 访问控制测试
```rust
#[test]
#[should_panic(expected = "Unauthorized")]
fn test_unauthorized_admin_action() {
    let env = Env::default();
    let attacker = Address::generate(&env);
    
    contract.update_platform_fee(&attacker, &500);
}
```

### 重入测试
```rust
#[test]
fn test_no_reentrancy_on_release() {
    // Attempt reentrancy attack
    // Verify state updated before external call
}
```

### 整数溢出测试
```rust
#[test]
fn test_fee_calculation_max_values() {
    let max_amount = i128::MAX;
    let fee = calculate_fee(max_amount, 10000);
    assert!(fee > 0);
    assert!(fee < max_amount);
}
```

## 基于属性的测试

### 属性测试
`proptest` 已经在使用它的 crate 中被声明为 dev-dependency，因此贡献者只需在将属性测试覆盖扩展到新的 crate 时才添加它：

```bash
cargo add proptest --dev --package escrow_contract
```

现有的示例位于 escrow 和 identity reputation crate 中，workspace 已经在那里包含了该依赖。

## 性能测试

关于基准测试的指导，请参考 `docs/PERFORMANCE.md` 中的权威指南。旧的 `cargo test --release -- --nocapture | grep "instructions"` 命令已被移除，因为它不会产生任何输出，且本 workspace 中并没有真实的性能测试支撑该命令。

## 最佳实践

1. **测试命名**：描述性强，以 `test_` 开头
2. **隔离性**：每个测试相互独立
3. **准备阶段**：使用辅助函数
4. **断言**：清晰、具体
5. **边界情况**：测试边界值
6. **错误情况**：测试所有错误
7. **状态变更**：验证所有影响
8. **事件**：断言事件已发出

## 持续集成

测试会在以下场景自动运行：
- 每次向 PR 提交代码时
- 每日安全审计
- 部署之前

参见 `.github/workflows/ci.yml`
