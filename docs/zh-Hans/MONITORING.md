# 监控与可观测性

FaniLab 智能合约的生产环境监控指南。

## 概述

全面的监控能够保障系统健康并实现问题的早期发现。

## 关键指标

### 合约指标
- **调用次数（Invocation Count）**：每个合约的总调用数
- **错误率（Error Rate）**：失败交易数 / 总交易数
- **Gas 消耗（Gas Usage）**：每个函数的平均值
- **响应时间（Response Time）**：账本（ledger）确认时间
- **活跃配送（Active Deliveries）**：当前进行中的配送数量

### 财务指标
- **总锁仓价值（TVL）**：所有托管（escrow）资金的总和
- **未追踪余额（Untracked Balance）**：按代币调用 `get_untracked_balance()`。表示 `contract_balance - total_locked`，用于指示被错误归类或被意外转入的资金（issue #188），正常情况下应为零或可忽略不计。
- **交易量（Volume）**：本周期处理的总金额
- **手续费收入（Fee Revenue）**：已收取的平台费用
- **平均配送金额（Average Delivery Value）**：托管金额的均值

### 用户指标
- **活跃用户（Active Users）**：本周期内的唯一地址数
- **新用户（New Users）**：首次使用的用户
- **司机数量（Driver Count）**：活跃司机数
- **完成率（Completion Rate）**：已送达数 / 已创建数

## 监控工具

### Stellar Horizon API
监控交易与合约事件：
```bash
# Watch contract events
curl "https://horizon.stellar.org/accounts/$CONTRACT_ID/operations?limit=200"
```

### 自定义索引器
使用 Stellar SDK 构建事件索引器：
```javascript
const server = new StellarSdk.Server('https://horizon.stellar.org');
server.operations()
  .forAccount(contractId)
  .cursor('now')
  .stream({
    onmessage: (record) => {
      // Process events
      console.log(record);
    }
  });
```

### 仪表盘（Grafana/Prometheus）
示例指标：
- 每小时合约调用数
- 错误率
- TVL 随时间的变化
- 活跃用户数

## 告警

### 严重告警（立即响应）
- 合约错误率 > 5%
- TVL 在 1 小时内下跌超过 20%
- **`untracked_balance_swept`**：协议层面的对外转账，可能将用户资金转移到任意接收方；一旦观察到该事件，或 `get_untracked_balance()` 不为零，应立即视为风险。
- **`protocol_pause_status_changed`**：紧急暂停开关被切换；任何暂停状态的变化都是全站级运营告警，可能代表事件响应或治理操作。
- 检测到管理员密钥泄露
- 合约余额不足

### 高优先级（1 小时内处理）
- 错误率 > 1%
- Gas 消耗激增超过 50%
- 跨合约调用失败
- 异常交易模式
- **`funds_frozen`**：托管资金进入争议/冻结状态，表示正在发生的资金保护事件，需要进行审查。
- **`escrow_holdback_marked`**：配送被确认为进入 `Holdback`（暂扣）状态；这是释放、争议或强制结算之前的中间状态，应关注其生命周期是否异常。
- **`dispute_force_resolved`**：超时驱动的结算触发了自动分账；这通常意味着争议停滞或存在争议，值得调查。
- **未追踪余额增长**（呈上升趋势——可能存在资金被反复错误归类）

### 中优先级（4 小时内处理）
- 警告：存储接近上限
- 已弃用函数的使用
- 交易确认缓慢

### 信息级
- 新版本已部署
- 管理员操作已执行
- 每日汇总报告

## 事件监控

### 需要监控的关键事件
```rust
// Escrow events
"escrow_funded"
"escrow_released"
"escrow_refunded"
"delivery_disputed"

// Delivery events
"delivery_created"
"driver_assigned"
"delivery_confirmed"
"delivery_cancelled"

// Admin events
"protocol_initialized"
"fee_updated"
"admin_transferred"
```

> 事件主题（topic）是传给合约中 `Symbol::new(...)` 的确切字符串。诸如 `ProtocolInitialized` 或 `FeeUpdated` 之类的 Rust 载荷类型并不是链上主题名，它们只是事件载荷中使用的结构体名称。

### 事件处理流水线
1. **捕获（Capture）**：监听 Horizon 流
2. **解析（Parse）**：提取事件数据
3. **存储（Store）**：保存到数据库
4. **分析（Analyze）**：检查异常
5. **告警（Alert）**：触发通知
6. **展示（Display）**：更新仪表盘

## 健康检查

### 合约健康
```bash
# Check contract is responsive
stellar contract invoke \
  --id $CONTRACT_ID \
  --network mainnet \
  -- get_protocol_version
```

### 余额健康
```bash
# Verify contract has sufficient balance
stellar account balance $CONTRACT_ADDRESS --network mainnet

# Check untracked balance (should be zero or negligible)
stellar contract invoke \
  --id $ESCROW_CONTRACT_ID \
  --network mainnet \
  -- get_untracked_balance \
  --token $TOKEN_ADDRESS
```

### 托管状态健康
```bash
# Verify TVL matches expected locked amount
stellar contract invoke \
  --id $ESCROW_CONTRACT_ID \
  --network mainnet \
  -- get_total_locked \
  --token $TOKEN_ADDRESS
```

### 状态健康
```bash
# Sample active deliveries
stellar contract invoke \
  --id $DELIVERY_CONTRACT \
  --network mainnet \
  -- get_delivery \
  --delivery_id 12345
```

## 日志分析

### 错误模式
监控以下内容：
- `Unauthorized` —— 访问控制问题
- `InsufficientFunds` —— 余额问题
- `InvalidState` —— 状态机违规
- `DeliveryNotFound` —— 数据完整性问题

### 使用模式
- 高峰使用时段
- 热门函数
- 平均配送生命周期时长
- 地理分布（链下数据）

## 性能监控

### Gas 分析
```bash
# Analyze gas usage per function
stellar contract invoke --id $CONTRACT_ID --fee-bump-account $ACCOUNT ...
```

### 瓶颈检测
- 响应缓慢的函数
- 存储热点
- 跨合约调用延迟

## 安全监控

### 威胁检测
- 异常访问模式
- 大额提款
- 高频合约调用（潜在的漏洞利用）
- 失败的授权尝试

### 审计轨迹
- 所有管理员操作
- 所有状态变更
- 所有资金流动

## 事件响应（Incident Response）

### 严重级别
1. **严重（Critical）**：系统宕机，资金处于风险之中
2. **高（High）**：主要功能不可用
3. **中（Medium）**：次要功能受影响
4. **低（Low）**：外观性问题

### 响应流程
1. **检测（Detect）**：告警被触发
2. **评估（Assess）**：确定严重程度
3. **遏制（Contain）**：限制损害范围
4. **解决（Resolve）**：部署修复
5. **沟通（Communicate）**：向用户通报
6. **复盘（Post-Mortem）**：总结经验教训

## 仪表盘

### 管理层仪表盘
- TVL
- 24 小时交易量
- 活跃用户
- 错误率

### 运营仪表盘
- 每个合约的调用次数
- 错误分类
- Gas 消耗趋势
- 响应时间
- **未追踪余额（按代币统计）**（应为零或可忽略不计）

### 财务仪表盘
- 手续费收入
- 平均配送金额
- 按资产分类的交易量
- 按交易量排名的头部用户
- **未追踪余额趋势**（用于发现资金错误归类问题）

## 告警配置示例

### Datadog/PagerDuty
```yaml
alerts:
  - name: High Error Rate
    condition: error_rate > 0.05
    severity: critical
    notify: ops-team
  
  - name: TVL Drop
    condition: tvl_change_1h < -0.2
    severity: critical
    notify: finance-team

  - name: Untracked Balance Detected
    condition: untracked_balance > 0
    severity: critical
    notify: finance-team
    runbook: "https://docs/runbooks/untracked-balance.md"
  
  - name: Gas Spike
    condition: avg_gas_30m > baseline * 1.5
    severity: high
    notify: dev-team
```

## 指标保留策略

- **实时**：24 小时（1 分钟粒度）
- **短期**：30 天（5 分钟粒度）
- **长期**：2 年（1 小时粒度）
- **归档**：永久保留（每日汇总）

## 最佳实践

1. **告警疲劳**：调优阈值以减少噪音
2. **上下文**：在告警中附带运行手册（runbook）
3. **冗余**：部署多套监控系统
4. **测试**：定期测试告警系统
5. **文档**：保持运行手册处于最新状态

---

**最后更新**：2026 年 1 月
