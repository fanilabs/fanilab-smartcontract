# FaniLab Smart Contract API Reference

This document describes the public API of the FaniLab smart contracts: their functions, events, errors, and data structures.

## Table of Contents

- [Overview](#overview)
- [Indexing & Enumeration](#indexing--enumeration)
- [Functions](#functions)
  - [createItem](#createitem)
  - [updateItem](#updateitem)
  - [transferItem](#transferitem)
  - [getItem](#getitem)
  - [getItemsByOwner](#getitemsbyowner)
  - [getTotalItems](#gettotalitems)
- [Events](#events)
  - [ItemCreated](#itemcreated)
  - [ItemUpdated](#itemupdated)
  - [ItemTransferred](#itemtransferred)
- [Errors](#errors)
- [Data Structures](#data-structures)
  - [Item](#item)
- [Examples](#examples)

## Overview

The FaniLab contracts manage a registry of items. Each item has an owner, a name, a description, and a status. The API is designed to be simple, predictable, and gas-efficient.

All functions are exposed through the main contract. Read functions are marked `view` and do not modify state. Write functions emit events and may revert with custom errors.

## Indexing & Enumeration

The contract maintains an internal index of items by ID and by owner. This allows efficient enumeration without scanning the entire storage.

- `getTotalItems()` returns the total number of items ever created.
- `getItemsByOwner(address owner)` returns the list of item IDs owned by `owner`.
- `getItem(uint256 id)` returns the item with the given ID.

Item IDs start at `1` and are never reused. When an item is transferred, the owner index is updated accordingly.

## Functions

### createItem

```solidity
function createItem(string calldata name, string calldata description) external returns (uint256 id)
```

Creates a new item owned by `msg.sender`.

**Parameters**

| Name | Type | Description |
| --- | --- | --- |
| `name` | `string` | The name of the item. Must not be empty. |
| `description` | `string` | A short description of the item. |

**Returns**

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the newly created item. |

**Reverts**

- `EmptyName` if `name` is empty.

**Emits**

- `ItemCreated`

### updateItem

```solidity
function updateItem(uint256 id, string calldata name, string calldata description) external
```

Updates the name and description of an existing item. Only the owner of the item can call this function.

**Parameters**

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the item to update. |
| `name` | `string` | The new name of the item. Must not be empty. |
| `description` | `string` | The new description of the item. |

**Reverts**

- `ItemNotFound` if the item does not exist.
- `NotOwner` if `msg.sender` is not the owner of the item.
- `EmptyName` if `name` is empty.

**Emits**

- `ItemUpdated`

### transferItem

```solidity
function transferItem(uint256 id, address to) external
```

Transfers ownership of an item to another address. Only the owner of the item can call this function.

**Parameters**

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the item to transfer. |
| `to` | `address` | The address of the new owner. Must not be the zero address. |

**Reverts**

- `ItemNotFound` if the item does not exist.
- `NotOwner` if `msg.sender` is not the owner of the item.
- `InvalidRecipient` if `to` is the zero address.

**Emits**

- `ItemTransferred`

### getItem

```solidity
function getItem(uint256 id) external view returns (Item memory item)
```

Returns the item with the given ID.

**Parameters**

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the item. |

**Returns**

| Name | Type | Description |
| --- | --- | --- |
| `item` | `Item` | The item data. |

**Reverts**

- `ItemNotFound` if the item does not exist.

### getItemsByOwner

```solidity
function getItemsByOwner(address owner) external view returns (uint256[] memory ids)
```

Returns the list of item IDs owned by `owner`.

**Parameters**

| Name | Type | Description |
| --- | --- | --- |
| `owner` | `address` | The address of the owner. |

**Returns**

| Name | Type | Description |
| --- | --- | --- |
| `ids` | `uint256[]` | The IDs of the items owned by `owner`. |

### getTotalItems

```solidity
function getTotalItems() external view returns (uint256 total)
```

Returns the total number of items ever created.

**Returns**

| Name | Type | Description |
| --- | --- | --- |
| `total` | `uint256` | The total number of items. |

## Events

### ItemCreated

```solidity
event ItemCreated(uint256 indexed id, address indexed owner, string name)
```

Emitted when a new item is created.

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the new item. |
| `owner` | `address` | The address of the item owner. |
| `name` | `string` | The name of the item. |

### ItemUpdated

```solidity
event ItemUpdated(uint256 indexed id, string name, string description)
```

Emitted when an item is updated.

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the updated item. |
| `name` | `string` | The new name of the item. |
| `description` | `string` | The new description of the item. |

### ItemTransferred

```solidity
event ItemTransferred(uint256 indexed id, address indexed from, address indexed to)
```

Emitted when an item is transferred.

| Name | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The ID of the transferred item. |
| `from` | `address` | The address of the previous owner. |
| `to` | `address` | The address of the new owner. |

## Errors

| Name | Description |
| --- | --- |
| `EmptyName` | The item name is empty. |
| `ItemNotFound` | The item does not exist. |
| `NotOwner` | The caller is not the owner of the item. |
| `InvalidRecipient` | The recipient address is invalid. |

## Data Structures

### Item

```solidity
struct Item {
    uint256 id;
    address owner;
    string name;
    string description;
    uint256 createdAt;
    uint256 updatedAt;
}
```

| Field | Type | Description |
| --- | --- | --- |
| `id` | `uint256` | The unique ID of the item. |
| `owner` | `address` | The address of the current owner. |
| `name` | `string` | The name of the item. |
| `description` | `string` | The description of the item. |
| `createdAt` | `uint256` | The timestamp when the item was created. |
| `updatedAt` | `uint256` | The timestamp when the item was last updated. |

## Examples

Create an item:

```solidity
uint256 id = fanilab.createItem("Widget", "A small widget");
```

Update an item:

```solidity
fanilab.updateItem(id, "Widget Pro", "An improved widget");
```

Transfer an item:

```solidity
fanilab.transferItem(id, recipient);
```

Read an item:

```solidity
Item memory item = fanilab.getItem(id);
```

List the items owned by an address:

```solidity
uint256[] memory ids = fanilab.getItemsByOwner(owner);
```

## See Also

- [Translations](../TRANSLATIONS.md)
- [English edition](../API.md)