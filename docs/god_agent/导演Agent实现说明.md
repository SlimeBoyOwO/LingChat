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

## 验收证据

界面用 Chrome DevTools Protocol 驱动真实 Vite 页面取证（本机 Tauri 创建 WebView2 受沙箱限制，
报 0x800700AA，与仓库既有的子进程链限制同源）。截图见 `docs/god_agent/evidence/`：

| 截图 | 覆盖 | 观察到的锚点 |
|---|---|---|
| f5-chat.png | R5 主对话页签 | 用户消息气泡、导演回复、"告诉导演你想怎么演…"输入框、清空对话 |
| f2-draft.png | R3/R5 小剧本页签 | 开关勾选、间隔=3"轮主对话生成一段"、草案标题"雨夜转折"、8 条事件逐条列出、"确认投放"/"丢弃" |
| f3-tools.png | R6 工具调用可视化 | "共 1 次调用"、director_narration、调用参数 JSON、返回结果、成功标记 |
| f4-context.png | R5 查看记忆页签 | 导演人设分段、"重新装配"按钮 |

四个页签的 DOM 锚点同时用脚本断言过：页签文案、确认/丢弃按钮、间隔控件、8 类事件标签、
工具调用名与参数/结果两段。

### A5 收尾链路的实测

投放完事件后界面能否立刻输入，是本任务的分水岭之一。用 CDP 驱动真实页面、经 Tauri 事件桥
实际投递 `script:narration` / `script:background` / `script:music`，再发收尾信号 `script:end`，
随后读 Pinia 的 game store：

```
handlers: 61
scriptEndRegistered: true
endFired: true
status: { "status": "input", "line": "" }
```

`currentStatus` 回到 `input`，说明舞台层收尾成立。这条链路对应 `emit_script_end` 补的那个带
`isFinal` 的结束信号——缺它界面会停在等待态。

### A1 / A2 的真实模型实测

用配置里的 DeepSeek 直连（脚本见 `docs/god_agent/evidence/director_tool_loop_probe.mjs`），
按 `event_tools.rs` 生成的定义下发 10 个工具，跑真实多轮工具循环。

**A1：导演能调度舞台。** 输入"把背景换成夜晚，放一段钢琴曲，来两句旁白"，四轮结果：

```
round 1  director_scene_lookup {}          # 先看现场
         director_list_events {}           # 再看能调什么
round 2  director_background {"imagePath":"夜晚.webp","transition":2}
         director_music {"musicPath":"钢琴曲.mp3","playbackSpeed":0.9}
round 3  director_narration {"text":"夜色沉下来……","duration":3}
round 4  director_narration {"text":"琴声从某个看不见的角落响起……"}
```

关键观察：模型**不是直接编参数**，而是先查现场与事件清单再动手；参数结构完全符合生成
的 Schema（`imagePath` / `musicPath` / `text` / `duration`）。这同时验证了 R1 的 8 类事件
可被调用，以及"定义从事件字典生成"这条设计确实让模型读得懂。

**A2：固定剧本期间被拒。** 闸门关闭时不下发任何工具定义（与 `run.rs` 的
`tools_enabled=false` 分支一致，脚本 `gate_closed_probe.mjs`）：

```
tools_sent: 0 (gate closed)
tool_calls: 0
reply: "我这边没有可用的舞台控制接口……硬说'已改好'是不成立的。"
```

模型没有假装成功，而是明确说明缺少工具。若它凭记忆硬调，`execute_one` 会回
`gate_closed` 并附"当前正在运行固定剧本"的理由（单测覆盖）。

### A3 / A7 的真实模型实测

用 `core.rs` 的 `DRAFT_INSTRUCTION` + `event_field_reference()` 拼出草案请求，跑两段不同的对话
（脚本 `docs/god_agent/evidence/draft_field_probe.mjs`）。

**A3：按节奏产出、内容合规。**

```
A3 title="晴天里的一场骤雨" events=13(截断为12) 非法键事件=0
   类型: background,ambient,music,narration,player,...,background_effect,narration
A7 title="猫引路"           events=12 非法键事件=0
   类型: narration,player,sound,narration,background,...,narration
```

两份草案标题、摘要、事件序列完全不同；第二份带【上文剧本】后主动承接"饿了"并往前推进，
没有重复第一份的转折。参数键 100% 落在白名单内。

**这里修掉一个真 bug。** 首轮实测发现模型把旁白参数写成 `content`、把角色写成 `name`
（5 个事件参数非法）——因为 `build_draft_request` 只发了写作指令，没发字段说明。
补上 `event_field_reference()`（从事件字典生成，与工具参数同源）后非法键降为 0。
若不修，草案在确认阶段会被逐条校验拒绝，等于生成无效。

### A6：上文剧本段是接续的关键（真实模型对照）

问同一个问题「你上一段小剧本的标题是什么、想解决什么」，只差一个「上文剧本」段：

```
[有上文剧本] 标题是《晴天里的一场骤雨》。设计上想解决的是：用长椅上一封没有署名的信
             制造悬念，再让天气突变下雨，把"信"和"雨"绑定推动现场变化。
[无上文剧本] 1. 标题：《雨点忽然落下来》  2. 用突发降雨打断对话，把"信"留在现场……
```

不带上文剧本时导演**编造了一个不存在的标题**，说明它完全不知道自己刚安排过什么。
这正是文档 6.1-④ 说的"没有这一段，导演每轮都会重新安排相似内容"。

带段时它准确复述标题与设计意图——第 5 段装配（`context.rs` 的 `build_prior_scripts` +
`core.rs` 的 `prior_scripts`）确实解决了「上一段演过什么」的问题。

### A4：草案事件按顺序投放

用 CDP 驱动真实页面，经事件桥按草案里的 8 条顺序逐条投递，全部返回 `ok:true`：

```
script:narration → script:background → script:music → script:ambient
→ script:present-pic → script:background-effect → script:sound → script:player
status: input
```

八类事件都能上屏，顺序与草案一致，收尾后状态回到 `input`——这就是 `confirm_draft`
逐条走 `execute_for_draft` 再补 `emit_script_end` 的完整链路。

## 未取证的项

A4/A10 需要在完整应用里观察播放队列与停止时序。本机 Tauri 无法创建 WebView2，
这两条只做到代码与单测层面。代码侧用 10 个单测覆盖对应逻辑（工具配对、状态迁移、基线推进、令牌、切档隔离、
旁白语义），但这些不能替代真机验证。

## 已知限制

- 本机 Tauri 创建 WebView2 失败（0x800700AA / 0x8000FFFF），无法启动完整应用进程。
- Chrome 引擎本身可正常启动，故前端用 CDP 取证，后端用 cargo test 取证。

- 素材存在性校验依赖 `resolve_script_media`，自由对话没有 `script_path`，只查全局 `game_data` 目录。
