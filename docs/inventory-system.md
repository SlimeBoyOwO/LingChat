# 背包系统

玩家背包：AI 与剧本可以发放物品，玩家在自由模式工具栏里看到并使用，使用后角色会针对它做出回应。

## 数据与存储

- 物品：`{ name, description, count }`，同名合并数量，单件上限 999。
- 存在存档全局变量 `inventory.items` 里，随存档隔离与另存；不另起数据库表。
- 每次变动落一次存档快照（未绑档时跳过），并向前端广播 `inventory:changed`，载荷是变更后的完整列表。

实现：`crates/ling-chat-main/src/ai_service/game_system/status_ops/inventory.rs`。

## AI 工具

| 工具               | 作用                                            | 参数                                                    |
| ------------------ | ----------------------------------------------- | ------------------------------------------------------- |
| `inventory_list`   | 查看玩家背包                                    | 无                                                      |
| `inventory_grant`  | 发放物品，同名合并数量                          | `name`（必填）、`description`、`count`（1–999，缺省 1） |
| `inventory_remove` | 收回或消耗物品，数量不够报错，扣到 0 时整项移除 | `name`（必填）、`count`（缺省 1）                       |

三个工具归在工具分组「背包」下，默认开启，可在工具设置里关闭。背包非空时，每轮请求会临时注入一句
「玩家背包里有：……」，只进本轮上下文，不写台词表。

## 剧本事件

`give_item`（流程类）：`name` 必填、`description`、`count` 缺省 1。剧本编辑器里的字段与词条来自事件 schema。

## 玩家使用物品

自由模式工具栏的背包面板列出物品与数量。点「使用」后：

1. 扣掉一个（剧本进行中不可用）。
2. 写入一句系统提示：「{玩家} 使用了背包里的「{物品}」（{描述}）。请结合这个物品做出回应。」
3. 拉起一轮 AI 回复。

## 接入位置

- 状态操作 `status_ops/inventory.rs`；工具 `tools/builtin/inventory.rs`；事件 `script_engine/events/give_item_event.rs`。
- 命令 `api/inventory.rs`（`get_inventory` / `use_inventory_item`），注册在 `src-tauri/src/app/commands.rs`。
- 前端 `src/stores/modules/inventory.ts`、`src/components/tools/InventoryPanel.vue`，挂在 `FreeModeTools.vue`；`src/api/tauri-events.ts` 监听 `inventory:changed`。
- 词条 `ui.inventory.*`、工具分组名与剧本编辑器事件词条，四种语言都要补。
