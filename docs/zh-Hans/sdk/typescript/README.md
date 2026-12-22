# FaniLab TypeScript SDK

用于与 Stellar Soroban 上的 FaniLab 智能合约交互的类型化 SDK。

> 状态说明：该软件包的版本号被刻意设定为 `0.2.0`，以与协议相关的 crate 版本保持一致，目前处于部分实现状态。工作区中包含可用的托管（escrow）与配送（delivery）客户端，以及本次更新中新增的其他合约客户端/类型，但该 SDK 尚未被视为稳定的生产级发布版本。

## 安装

```bash
npm install @fanilab/sdk
```

## 运行时支持

该 SDK 在 `package.json` 中（通过 `engines` 与 `browser` 字段）声明了其支持的运行时环境。

| 运行时 | 支持程度 | 说明 |
|---|---|---|
| Node.js | `>=18` | 主要目标环境。使用内置的 `Buffer` 及 Node 全局对象。 |
| 浏览器 | 尽力支持 | 需要下方列出的 polyfill。目前尚未提供专门的浏览器构建包。 |
| Deno / Bun | 未经测试 | 配合 Node 兼容模式标志可能可用；并非官方支持的环境。 |

### 浏览器环境中的用法与所需的 polyfill

该 SDK 依赖于 Node 的全局对象（`Buffer`、`process`）及 Node 类型。在为浏览器环境打包时，你必须提供以下 polyfill：

- `Buffer` —— 例如使用 `buffer` 这个包，并通过全局变量或你所用打包工具的 `ProvidePlugin`/`define` 机制将其暴露出来。
- `process` —— 例如使用 `process` 这个包，或提供一个最简化的 `{ env: {} }` 垫片（shim）。

示例（webpack）：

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

示例（Vite）：

```js
// vite.config.js
export default {
  define: { global: 'globalThis' },
  resolve: { alias: { buffer: 'buffer' } },
};
```

### 验证浏览器安全导入

配置好 polyfill 之后，请在一个类浏览器环境中确认该 SDK 能够正常导入：

```bash
node -e "require('@fanilab/sdk'); console.log('sdk import ok')"
```

如需进行浏览器端的冒烟测试，请在你的打包工具入口文件中导入该软件包，并确认构建成功，且不出现未解析的 `Buffer`/`process` 相关错误。

## SDK 状态

该软件包目前是一个类型化的 API 预览版，而非一个已接入链上运行时的客户端。生成的方法签名已经就绪，但本仓库当前快照中底层的 Soroban 调用层尚未完成。下方的示例在运行时会刻意以一条清晰的“未实现”提示信息失败，而不会悄悄假装某次链上调用已经发生。

### 已实现 与 仅预览

| 客户端 | 状态 | 说明 |
|---|---|---|
| EscrowClient | 仅预览 | 已提供类型签名与参数结构；检入的示例中尚未实现真实的链上调用。 |
| DeliveryClient | 仅预览 | 对配送相关方法及元数据负载而言，情况与上面相同。 |
| DisputeResolutionClient | 仅预览 | 纠纷生命周期、投票及裁决方法均已完成类型化；尚未实现真实的链上调用。 |
| IdentityReputationClient | 仅预览 | 身份注册及信誉评分方法均已完成类型化；尚未实现真实的链上调用。 |
| FleetManagementClient | 仅预览 | 车队创建、成员管理及司机管理方法均已完成类型化；尚未实现真实的链上调用。 |
| SettlementClient | 仅预览 | 结算批处理及付款方法均已完成类型化；尚未实现真实的链上调用。 |

## 快速开始

### 初始化客户端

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

### 创建一笔托管

```typescript
import { EscrowClient } from '@fanilab/sdk';

const client = new EscrowClient('CABC...');

const result = await client.createEscrow({
  sender: 'GA123...',
  recipient: 'GB456...',
  driver: 'GC789...',
  deliveryId: BigInt(1),
  token: 'CCDE...',
  amount: BigInt(1_000_000_000), // 100 XLM（假设为 7 位小数）
  fleetId: BigInt(1),
});
```

### 释放托管

```typescript
await client.releaseEscrow({
  caller: 'GA123...',
  deliveryId: BigInt(1),
});
```

### 获取托管详情

```typescript
const escrow = await client.getEscrow(BigInt(1));
console.log(escrow.status); // EscrowStatus.Released
console.log(escrow.amount); // BigInt(1_000_000_000)
```

### 发起并解决一起纠纷

```typescript
import { DisputeResolutionClient } from '@fanilab/sdk';

const disputeClient = new DisputeResolutionClient('CDIS...', invocation);

// 针对某次配送发起纠纷
await disputeClient.raiseDispute({
  caller: 'GA123...',
  deliveryId: BigInt(1),
});

// 以有利于司机的方式裁决该纠纷
await disputeClient.resolveDispute({
  caller: 'GADMIN...',
  deliveryId: BigInt(1),
  releaseToDriver: true,
});

const dispute = await disputeClient.getDispute(BigInt(1));
console.log(dispute.status); // DisputeStatus.Resolved
```

### 管理车队

```typescript
import { FleetManagementClient } from '@fanilab/sdk';

const fleetClient = new FleetManagementClient('CFLT...', invocation);

// 创建一个归调用者所有的车队
const fleetId = await fleetClient.createFleet({
  owner: 'GA123...',
  name: 'Downtown Couriers',
});

// 向车队中添加一名司机
await fleetClient.addDriver({
  caller: 'GA123...',
  fleetId,
  driver: 'GC789...',
});

const fleet = await fleetClient.getFleet(fleetId);
console.log(fleet.drivers); // ['GC789...']
```

## 错误处理

该 SDK 会将合约失败以类型化的错误枚举形式暴露出来，使调用方可以针对具体的失败模式进行分支处理，而不必解析字符串。每个客户端都会导出自己的错误枚举（例如 `EscrowError`、`DeliveryError`、`DisputeResolutionError`、`FleetManagementError` 以及 `SettlementError`）。

```typescript
import { EscrowClient, EscrowError } from '@fanilab/sdk';

try {
  await client.releaseEscrow({ caller: 'GA123...', deliveryId: BigInt(1) });
} catch (err) {
  if (err instanceof EscrowError) {
    switch (err.code) {
      case EscrowErrorCode.Unauthorized:
        console.error('调用者无权释放该笔托管');
        break;
      case EscrowErrorCode.EscrowNotFound:
        console.error('该配送不存在对应的托管记录');
        break;
      case EscrowErrorCode.InvalidState:
        console.error('托管当前状态不允许被释放');
        break;
      default:
        throw err;
    }
  } else {
    throw err;
  }
}
```

## API 参考

### EscrowClient

#### 方法

##### `init(params: InitParams, options?: ContractInvokeOptions): Promise<void>`
使用管理员及费用配置初始化托管合约。

**参数：**
- `params.admin`：管理员地址
- `params.token`：代币合约地址
- `params.platformFeeBps`：以基点表示的平台手续费（0-1000）

##### `createEscrow(params: CreateEscrowParams, options?: ContractInvokeOptions): Promise<string>`
为一次配送创建新的托管。

**参数：**
- `params.sender`：为该托管提供资金的地址
- `params.recipient`：接收配送确认的地址
- `params.driver`：配送司机的地址
- `params.deliveryId`：唯一的配送标识符
- `params.token`：代币合约地址
- `params.amount`：以代币单位表示的托管金额
- `params.fleetId`：（可选）若司机隶属于某个车队，则为该车队 ID

##### `releaseEscrow(params: ReleaseEscrowParams, options?: ContractInvokeOptions): Promise<void>`
在配送确认后，将托管资金释放给司机。

**参数：**
- `params.caller`：已获授权的调用者（管理员或收件人）
- `params.deliveryId`：配送标识符

##### `refundEscrow(params: RefundEscrowParams, options?: ContractInvokeOptions): Promise<void>`
将托管资金退还给发件人。

**参数：**
- `params.caller`：已获授权的调用者（管理员或发件人）
- `params.deliveryId`：配送标识符

##### `raiseDispute(params: RaiseDisputeParams, options?: ContractInvokeOptions): Promise<void>`
针对某笔托管发起纠纷。

**参数：**
- `params.caller`：纠纷发起方（发件人、收件人或司机）
- `params.deliveryId`：配送标识符

##### `resolveDispute(params: ResolveDisputeParams, options?: ContractInvokeOptions): Promise<void>`
通过将资金释放给司机或退还给发件人来解决纠纷。

**参数：**
- `params.caller`：管理员地址（必填）
- `params.deliveryId`：配送标识符
- `params.releaseToDriver`：`true` 表示向司机付款，`false` 表示退还给发件人

##### `resolveDisputeSplit(params: ResolveDisputeSplitParams, options?: ContractInvokeOptions): Promise<void>`
通过在发件人与司机之间拆分资金来解决纠纷。

**参数：**
- `params.caller`：管理员地址（必填）
- `params.deliveryId`：配送标识符
- `params.senderShareBps`：以基点表示的发件人份额（0-10000）

##### `getPlatformFee(): Promise<number>`
获取当前以基点表示的平台手续费。

##### `getAdmin(): Promise<string>`
获取管理员地
