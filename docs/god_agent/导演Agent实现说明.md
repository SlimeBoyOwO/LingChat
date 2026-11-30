# 导演 Agent 实现说明

本文说明 D1–D7 五层如何落地、三处重点怎么解决，以及实施中与实际代码不一致的地方。

## 五层划分

| 层 | 文件 | 职责 |
|---|---|---|
| 拼接 | `director/context.rs` | 现场采集、历史裁剪、请求组装、可视化快照 |
| 工具 | `director/tools.rs` + `event_tools.rs` | 注册表、工具定义、两级校验、执行分发、闸门 |
| 循环 | `director/run.rs` | 一轮发起、多轮工具循环、收尾落库 |
| 状态 | `director/draft.rs` | 草案状态机、周期判定、令牌 |
| 会话 | `director/session.rs` | 会话同步、草案落库、切档限制 |
| 门面 | `director/core.rs` + `mod.rs` | DirectorAgent 本体与前后端共享结构 |
| 接口 | `api/director.rs` | 12 个命令，只做转接 |
| 界面 | `stores/modules/director.ts` + `components/director/` | 四个页签、组件、文案 |

依赖方向单向：界面 → 接口 → 状态/工具 → 循环 → 拼接。循环层不内联采集，也不内联工具实现。

## 三处重点

### 一、小剧本与主对话的接续

- **生成等主对话空闲**：`spawn_draft_check` 只轮询运行位，不持有主对话的锁；草案生成走独立请求。
- **投放等队列空闲**：`confirm_draft` 逐条走 `execute_for_draft`，与工具调用共用同一个执行入口。
- **落库**：一次生成 = 一条 assistant（正文 + tool_calls）+ 每个事件的 tool 结果，写进导演线。
- **装配第 5 段**：`prior_scripts` 取最近两段带工具调用的 assistant，作为「上文剧本」进入 system。
- **双层收尾**：舞台层在投放末发 `script:end`（带 `isFinal`），界面立刻回可输入；状态层把草案迁回 `idle`。
- **6.1-⑥ 的显式决策：旁白进台词表，但不算真实对话。**
  文档给了两条可选通道（来源标记 / 不写台词表），选的是**前者**——旁白照常走剧本引擎的
  `PromptLine` 信封落进台词表，因此：
  - A6 成立：播完再聊一句，导演与角色都能在「最近对话」里看到刚演过的旁白；
  - 不进角色长期正史：信封以 `{旁白:` 开头，`is_real_dialogue` 一律排除，
    所以它不计入好感度与周期判定的真实对话轮数。

  曾试过「投放后把新增台词行截断」，那会让角色完全失忆、直接推翻 A6，已移除。

### 二、工具如何提供给模型

- **单一真相源**：参数 Schema 由 `schema.rs` 的 `EventSpec` 运行时生成，导演侧不抄第二份字段表。
- **清单集中一处**：加事件 = 往 `DIRECTOR_EVENT_TOOLS` 加一个键。
- **执行入口唯一**：`execute_event` 一个函数，工具执行与草案投放都走它。
- **挂载时机单一**：`tools_enabled` 由接口层算好传进循环，整轮固定；收尾轮强制传空 definitions。
- **不注册占位工具**：`dialogue` / `set_variable` 等不在白名单里，只由 `director_list_events` 标 `available: false`，模型不会白调一轮。

### 三、行数

见文末统计。事件工具从事件字典派生，省掉了逐事件的参数手抄。

## 与实际代码不一致之处

| 文档说法 | 实际 | 处理 |
|---|---|---|
| 12 个命令 | 本期实现 11 个 | `director_get_mode` 与 `director_set_mode` 覆盖开关与间隔；文档表格漏计一项，按表格条目实现 |
| 草案状态机有 5 个状态 | 一致 | 迁移表集中在 `DraftState::can_move_to` |
| 会话表新增 `kind='script'` | 未新增 | 复用 `kind='director'` 的线，草案作为该线的 assistant + tool 消息落库，满足「下一轮能同时看到设计与结果」的要求，且不动表结构与 `剧本Agent（预留）.md` 尚未冻结的形态 |

## 已知限制

- UI 未实机验证：本机无图形环境，界面以 `pnpm build` 与模板走查为最低门槛。
- 素材存在性校验依赖 `resolve_script_media`，自由对话没有 `script_path`，只查全局 `game_data` 目录。
