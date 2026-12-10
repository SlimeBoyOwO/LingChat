# 数值系统

可配置的数值定义表（好感、金钱、体力……）加每存档各自的当前值。定义对所有存档生效，AI 用工具读写当前值。

## 定义表

- 存在 `<data_dir>/game_data/stats.json`，全局共用一套。
- 每条定义：`key`（唯一，AI 工具与存档按它引用）、`name`、`description`、`unit`、`min` / `max`（可留空表示不限）、`default`（新存档的初始值）。
- 校验：键非空、不超过 64 个字符且不含控制字符；名称必填；初值与范围必须是有效数字；下限不能大于上限；初值不能超出范围；键不能重复。
- 在「设置 → 数值」里编辑；保存时会清掉存档里已不存在数值的残留值。

实现：`crates/ling-chat-main/src/ai_service/game_system/stat_store.rs`。

## 当前值

- 存在存档全局变量 `stats.values`，随存档隔离与另存；不另起数据库表。
- 没记录过的键取定义初值；读写都先夹进定义范围。
- 等于初值时删掉记录，存档里只留偏离初值的数值。
- 每次变动落一次存档快照（未绑档时跳过），并向前端广播 `stats:changed`，载荷是变更后的完整列表。

实现：`crates/ling-chat-main/src/ai_service/game_system/status_ops/stats.rs`。

## AI 工具

| 工具        | 作用                                         | 参数                                 |
| ----------- | -------------------------------------------- | ------------------------------------ |
| `stat_list` | 查看全部数值（键、名称、说明、范围与当前值） | 无                                   |
| `stat_set`  | 把某个数值直接设为指定值                     | `key`、`value`（必填）               |
| `stat_add`  | 给某个数值加减                               | `key`、`delta`（必填，负数表示减少） |

`key` 先精确匹配，再忽略大小写，最后按展示名匹配（模型常把名称当键传）。超出范围的值会被夹到边界。

三个工具归在工具分组「数值」下，默认开启。配置了数值时，每轮请求会临时注入一句
「当前数值：……数值变化请用数值工具修改，不要只在台词里口头描述。」，只进本轮上下文，不写台词表。

## 玩家界面

- 自由模式工具栏的数值面板列出每项的名称、当前值、单位与说明；有上下限的数值显示进度条。
- 「设置 → 数值」编辑定义表。

## 接入位置

- 定义表 `game_system/stat_store.rs`；状态操作 `status_ops/stats.rs`；工具 `tools/builtin/stats.rs`。
- 命令 `api/stats.rs`（`get_stats` / `get_stat_definitions` / `save_stat_definitions`），注册在 `src-tauri/src/app/commands.rs`。
- 前端 `src/stores/modules/stats.ts`、`src/components/tools/StatsPanel.vue`（挂在 `FreeModeTools.vue`）、`src/components/settings/pages/SettingsStats.vue`；`src/api/tauri-events.ts` 监听 `stats:changed`。
- 词条 `settings.stats.*`、`ui.stats.*`、导航与工具分组名，四种语言都要补。
