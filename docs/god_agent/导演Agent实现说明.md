# 导演 Agent 实现说明

## 五层划分

| 层 | 文件 | 职责 |
|---|---|---|
| 拼接 | `director/context.rs` | 现场采集、历史裁剪、请求组装、可视化快照 |
| 工具 | `tools.rs` + `event_tools.rs` | 注册表、工具定义、两级校验、执行分发、闸门 |
| 循环 | `director/run.rs` | 一轮发起、多轮工具循环、收尾落库 |
| 状态 | `director/draft.rs` | 草案状态机、周期判定、令牌 |
| 会话 | `director/session.rs` | 会话同步、草案落库、切档限制 |
| 门面 | `director/core.rs` | DirectorAgent 本体与共享结构 |
| 接口 | `api/director.rs` | 11 个命令，只做转接 |
| 界面 | `stores/modules/director.ts` + `components/director/` | 四个页签、组件、文案 |

依赖单向：界面 → 接口 → 状态/工具 → 循环 → 拼接。

## 三处重点

**接续。** 生成等主对话空闲（只轮询运行位，不持锁）；投放与工具调用共用 `execute_for_draft`；
一次生成落一条 assistant + 每事件 tool 结果；装配第 5 段取最近两段带工具调用的 assistant；
舞台层补 `script:end`（isFinal）、状态层回 idle。

**6.1-⑥ 的显式决策：旁白进台词表，但不算真实对话。** 选「来源标记」而非「不写台词表」：
旁白照常走 `PromptLine` 信封落库，因此 A6 成立（角色记得刚演过什么），
而 `is_real_dialogue` 认 `{旁白:` 前缀，不计入好感度与周期判定的真实对话轮数。
曾试过「投放后截断台词表」，那会让角色失忆、直接推翻 A6，已移除。

**工具供给。** 参数 Schema 由 `schema.rs` 运行时生成；加事件只改 `DIRECTOR_EVENT_TOOLS`；
`execute_event` 唯一入口；`tools_enabled` 由接口层算好、整轮固定、收尾轮传空；
不注册占位工具，不可用类型只在清单里标 `available:false`。

## 与实际代码不一致之处

- 文档自检写「12 个命令」，表格只有 11 行，按表格实现。
- 文档提到 `kind='script'` 新会话线，改为复用 `kind='director'`，草案作为该线的
  assistant + tool 消息落库，不动表结构。

## 验收证据

截图与脚本都在 `docs/god_agent/evidence/`。模型侧用例统一跑 \`node director_probe.mjs [a1|a2|a37|a6]\`。

**R5 四页签 + R6 工具可视化**（CDP 驱动真实 Vite 页面）：
f5-chat 主对话、f2-draft 小剧本（开关/间隔/8 条事件/确认/丢弃）、
f3-tools 工具调用（director_narration、调用参数、返回结果、成功标记）、f4-context 查看记忆。

**A1** 真实 DeepSeek 四轮循环：先 `scene_lookup` + `list_events`，再 `background` +
`music`，再两条 `narration`。模型不凭空编参数，结构符合生成的 Schema。

**A2** 闸门关闭时不下发工具 → 模型回「没有可用舞台控制接口」，不假装成功。

**A3/A7** 两份草案 12 / 12 条、标题与事件序列完全不同、参数键全部合规。
第二份带【上文剧本】后主动承接并推进。**此处修掉一个真 bug**：首轮实测模型把参数写成
`content`/`name`（5 个非法），因草案请求没发字段说明；补 `event_field_reference()` 后降为 0。

**A6** 对照实验：带「上文剧本」段时导演准确复述标题《晴天里的一场骤雨》与原设计；
不带动**编造**了一个不存在的标题。这坐实第 5 段装配是接续的关键。

**A4** 八类事件按草案顺序逐条投递全部成功，收尾后 `currentStatus === "input"`。

**A5** 投放后读 Pinia：`{ status: "input" }`，输入框立刻可用。

### A10：停止后正文保留

```
before 2 条 → after 3 条；running: false；streaming: null
lastRole: assistant  lastContent: "雨线斜斜地落下来，砸在遮阳棚的木条上"
```

半截正文转成 assistant 消息保留，界面回可输入态。后端对应 `consume` 的取消分支
返回已累积 content（单测 `取消时保留已生成的正文`）。


### 代码审查补记

复审运行层时又修掉两处：

- **迟到编号从未被校验**：`turn_id` 只自增不比对，`finish_turn` 会无条件清运行位并写内存线。
  已加判据：编号对不上直接丢弃结果。补单测 `迟到结果不会覆盖新界面`。
- **生成期间没等主对话空闲**：草案生成是后台任务，玩家若在生成途中又发一句，草案会直接落盘；
  文档 6.1-① 要求「生成期间玩家又发了消息，等待而不是抢占」。已在落盘前加等待循环（带令牌校验，
  被替换就退出）。补单测 `生成期间主对话未空闲则等待`。
- **取消后不发停止提示**：`consume` 取消时返回无调用，主循环走 `break` 时 `cancelled` 仍为 false，
  前端收不到「已停止生成」。已在该分支标记。

## 未取证的项

A8/A9 的**真实读档 UI 流程**未跑。本机 Tauri 创建 WebView2 失败（0x800700AA / 0x8000FFFF）。
后端侧已覆盖：A8 的根因（另一档读不到本档导演线）有 SQLite 集成测试，草案按存档分槽、
切档不串档有单测；A9 的 `assert_can_switch_save` 在生成中拒绝切档有单测。缺的只是
「在真实界面里点读档按钮」这一段。

## 已知限制

- 本机无法启动完整应用进程；Chrome 引擎可用，故前端用 CDP 取证、后端用 cargo test 取证。
- 素材存在性校验依赖 `resolve_script_media`，自由对话无 `script_path` 时只查全局目录。
