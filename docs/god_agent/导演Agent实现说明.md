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

**接续。** 生成等主对话空闲；投放与工具调用共用 `execute_for_draft`；一次生成落一条 assistant +
每事件 tool 结果；装配第 5 段取最近两段带工具调用的 assistant；舞台层补 `script:end`（isFinal）、
状态层回 idle。

**6.1-⑥ 的显式决策：旁白进台词表，但不算真实对话。** 选「来源标记」而非「不写台词表」：
旁白走 `PromptLine` 信封落库，A6 因而成立（角色记得刚演过什么），而 `is_real_dialogue`
认 `{旁白:` 前缀，不计入好感度与周期判定的真实对话轮数。曾试过「投放后截断台词表」，
那会让角色失忆、直接推翻 A6，已移除。

**工具供给。** 参数 Schema 由 `schema.rs` 运行时生成；加事件只改 `DIRECTOR_EVENT_TOOLS`；
`execute_event` 唯一入口；`tools_enabled` 由接口层算好、整轮固定、收尾轮传空；
不注册占位工具，不可用类型只标 `available:false`。

## 与实际代码不一致之处

- 文档自检写「12 个命令」，表格只有 11 行，按表格实现。
- 文档提 `kind='script'` 新会话线，改为复用 `kind='director'`，不动表结构。

## 验收证据

截图与脚本都在 `docs/god_agent/evidence/`。模型侧用例跑 `node director_probe.mjs [a1|a2|a37|a6]`。

**R5/R6**（CDP 驱动真实页面）：f5-chat 主对话、f2-draft 小剧本（开关/间隔/8 条事件/确认/丢弃）、
f3-tools 工具调用（名、参数、结果、成功标记）、f4-context 查看记忆。

**A1** 真实 DeepSeek 四轮循环：先 `scene_lookup`+`list_events`，再 `background`+`music`，
再两条 `narration`。模型不凭空编参数。

**A2** 闸门关闭不下发工具 → 模型回「没有可用舞台控制接口」，不假装成功。

**A3/A7** 两份草案 12/12 条、标题与序列完全不同、参数键全合规；带【上文剧本】后主动承接。
**此处修掉一个真 bug**：首轮实测模型把参数写成 `content`/`name`，因草案请求没发字段说明；
补 `event_field_reference()` 后非法键降为 0。

**A6** 对照实验：带上文剧本段时准确复述标题与原设计；不带时**编造**了不存在的标题。

**A4** 八类事件按序投递全成功，收尾后 `currentStatus === "input"`。

**A5** 投放后读 Pinia：`{ status: "input" }`。

**A10** 停止后半截正文（2→3 条）转为 assistant 消息保留，`running:false`。

## 代码审查补记

- **迟到编号从未被校验**：`turn_id` 只自增不比对，`finish_turn` 会无条件清运行位。已加判据。
- **生成期间没等主对话空闲**：草案会在玩家又发消息时直接落盘，违反 6.1-①。已加带令牌校验的等待循环。
- **取消后不发停止提示**：`consume` 取消返回无调用使 `cancelled` 保持 false。已标记。
- **草案槽默认间隔为 0**：新档会每轮触发。改为显式 `DEFAULT_INTERVAL`。

- **开关与间隔重启即丢**：`set_mode` 只写内存槽，前端也把它排除在持久化外，等于每次启动都被重置。
  已改为落 `settings.json`（`director.draft_enabled` / `director.draft_interval`），
  启动时 `restore_mode` 灌回。补两个单测覆盖设置读回与钳制。

## 未取证的项

A8/A9 的**真实界面操作**未跑（本机 Tauri 创建 WebView2 失败，0x800700AA / 0x8000FFFF）。
行为本身已由端到端测试覆盖：`切档后端到端不串档` 用真实 SQLite 建两份存档、各写一条导演线、
切过去再切回来验证读到的是各自的；`生成中切档被拒且状态不变` 验证生成期间拒绝切档、
丢弃后又能切。缺的只是"在界面上手点读档按钮"这一步。

## 已知限制

- 本机无法启动完整应用进程；Chrome 可用，故前端用 CDP、后端用 cargo test 取证。
- 素材校验依赖 `resolve_script_media`，自由对话无 `script_path` 时只查全局目录。
