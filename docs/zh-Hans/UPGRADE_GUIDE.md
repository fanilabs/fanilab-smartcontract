# 合约升级指南

> 本文档为简体中文版；英文原版见 [English](../UPGRADE_GUIDE.md)。

本指南介绍如何在 Stellar Soroban 上安全地升级 FaniLab 智能合约（Smart Contract）。

## 概述

Soroban 合约在设计上即可升级。本指南涵盖安全升级的完整流程。

## 升级前检查清单

- [ ] 新版本已在 Testnet 上完成充分测试
- [ ] 已完成安全审计（针对重大变更）
- [ ] 已记录迁移路径
- [ ] 已准备好回滚方案
- [ ] 已通知用户（提前 48 小时）
- [ ] 已安排停机窗口（如需要）
- [ ] 已备份当前状态

## 升级类型

### 1. 缺陷修复（Patch）
- 轻微的缺陷修复
- 不改变状态
- 不改变接口

### 2. 功能新增（Minor）
- 新增函数
- 现有函数保持不变
- 可能新增存储键

### 3. 破坏性变更（Major）
- 接口发生变化
- 需要状态迁移
- 需要与前端/后端协同配合

## 升级流程

### 第 1 步：构建新版本
```bash
# Update version in Cargo.toml
# Build optimized WASM
cargo build --target wasm32-unknown-unknown --release
wasm-opt -Oz target/wasm32-unknown-unknown/release/contract.wasm -o contract_v2.wasm
```

### 第 2 步：部署到 Testnet
```bash
stellar contract deploy \
  --wasm contract_v2.wasm \
  --source deployer \
  --network testnet
```

### 第 3 步：充分测试
- 运行完整测试套件
- 如有需要，测试迁移逻辑
- 验证所有函数
- 检查 gas 用量

### 第 4 步：部署到 Mainnet
```bash
stellar contract deploy \
  --wasm contract_v2.wasm \
  --source deployer \
  --network mainnet
```

### 第 5 步：更新引用
在以下位置更新合约地址：
- 前端应用
- 后端服务
- 文档
- 监控系统

### 第 6 步：验证
```bash
# Test critical functions
stellar contract invoke --id $NEW_CONTRACT_ID --network mainnet -- get_admin
```

## 状态迁移

如果状态结构发生变化：

```rust
// Add migration function
pub fn migrate_to_v2(env: Env) {
    let admin = get_admin(&env);
    admin.require_auth();
    
    // Read old state
    let old_data = load_old_format(&env);
    
    // Transform to new format
    let new_data = transform(old_data);
    
    // Save new state
    save_new_format(&env, new_data);
}
```

## 回滚流程

如果发现问题：

1. **评估影响**：判断严重程度
2. **尽可能暂停**：如可用，调用 pause 函数
3. **通知用户**：立即沟通
4. **重新部署上一版本**：重新部署可用版本
5. **更新引用**：指回旧合约
6. **事后复盘**：记录问题原因

## 版本兼容性

### 合约版本
- Major：破坏性变更（1.0.0 → 2.0.0）
- Minor：新功能（1.0.0 → 1.1.0）
- Patch：缺陷修复（1.0.0 → 1.0.1）

### 前端兼容性
维护兼容性矩阵：
| 合约 | 前端 | 是否兼容 |
|----------|----------|------------|
| 1.0.x    | 1.0.x    | ✅         |
| 1.0.x    | 1.1.x    | ✅         |
| 2.0.x    | 1.x.x    | ❌         |

## 测试升级

```rust
#[test]
fn test_upgrade_preserves_state() {
    // Deploy v1
    let v1_id = deploy_contract_v1(&env);
    
    // Set some state
    v1.init(&admin, &token, &250);
    
    // Deploy v2 at same address
    let v2_id = deploy_contract_v2(&env);
    
    // Verify state preserved
    assert_eq!(v2.get_admin(), admin);
}
```

## 沟通计划

### 升级前（提前 48 小时）
- Twitter 公告
- Discord 通知
- 向活跃用户发送邮件
- 更新状态页

### 升级期间
- 实时更新
- 预期停机时间
- 进度通报

### 升级后
- 发布成功公告
- 突出新功能
- 开放支持渠道

## 紧急升级

针对关键安全修复：
1. 立即部署修复
2. 在部署期间通知用户
3. 24 小时内完成事后复盘
4. 90 天后公开披露

---

**最后更新**：2026 年 1 月
