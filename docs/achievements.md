# 游戏成就扩展说明

游戏成就分为【进度】【成就】【挑战】三类。新增一个内置成就只需要两步：先在目录里登记，再在合适的位置触发解锁。

## 1. 在目录中登记

目录文件是 `crates/ling-chat-main/src/achievements/catalog.json`，编译时内嵌，修改后需要重新编译。层级为「大分类 → 小分类页 → 成就」，文件里的顺序就是界面上的展示顺序。

```json
{
  "id": "first_xxx",
  "type": "progress",
  "title": "标题",
  "requirement": "任务需求，显示在详情的「任务」栏",
  "description": "介绍，显示在详情底部",
  "icon": "sparkles",
  "target_progress": 1,
  "pos": [2, 1],
  "parents": ["first_chat"],
  "hidden": false
}
```

| 字段              | 说明                                                                                                                                                                          |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`              | 全局唯一。剧本编辑器会禁止剧本成就使用内置 id                                                                                                                                 |
| `type`            | `progress`（圆形）、`achievement`（圆角方形）、`challenge`（金色尖角，弹窗用稀有音效）                                                                                        |
| `icon`            | 填内置图标键名时，键名需要登记在 `src/components/settings/pages/achievement/icons.ts`，未登记的显示奖杯；填带扩展名的路径时，按图片或 svg 显示                                |
| `target_progress` | 大于 1 时为计数型成就，节点下方会显示进度条                                                                                                                                   |
| `pos` / `parents` | 可选。页内只要有一个成就带 `pos`，整页就按连线图展示，否则为图标列表。`pos` 是 `[列, 行]`；`parents` 只用来画连线，不影响能否解锁。子节点要放在父节点右侧，否则连线会压到标题 |
| `hidden`          | 解锁前标题、任务、描述都显示为 ???                                                                                                                                            |

新增分类或页面时，直接在 JSON 中添加即可。「其他」分类下的「剧本成就」页（id 为 `script`）会自动收纳剧本运行时发放的成就，不要删除它。

## 2. 触发解锁

解锁是幂等的：已解锁的成就会直接跳过，不会重复弹窗，所以在高频路径里调用也没有问题。

- **前端**：`unlockAchievement("first_xxx")`（来自 `@/api/services/achievement`），用于纯界面操作，例如打开某个窗口、点击某个开关。
- **后端（异步）**：`crate::achievements::unlock_by_id(&app, "first_xxx").await`
- **后端（同步函数里）**：`crate::achievements::spawn_unlock(&app, "first_xxx")`
- **计数型**：在 `achievements/triggers.rs` 中对目标成就调用 `increment_progress(id, n)`，然后把返回的成就逐个通过 `achievement:unlocked` 事件发出（参照聊天次数的写法）。

触发点尽量放在「用户手动操作」的命令里。AI 工具、剧本和存档恢复也可能走到同一段状态，放错位置会被它们误触发。

## 3. 测试

成就页右上角的「重置本页进度」按钮只在 dev 构建中显示，可以把当前页的成就恢复为未解锁，方便反复测试。进度保存在 `data/game_data/achievement.json`。
