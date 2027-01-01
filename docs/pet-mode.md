# 桌宠投影模式（pet 窗）

桌宠模式不是主窗口里的透明小窗，也不再有独立气泡窗：`pet` 是一个独立 webview 窗口，主窗口隐藏但**继续跑事件队列**，是对话状态机的唯一权威；桌宠窗只渲染主窗口投影过来的展示状态。与投屏（`cast:mirror`）是同一思路的两套互不相通的镜像。

## 窗口与生命周期

- 窗口 label `pet`，入口 `index.html?window=pet`（`api/pet.rs` 的 `ensure_pet_window`）。`main.ts` 按 `?window=` 分流：该窗只注册 `initializePetWindowListeners`（角色切换 / 换装 / 好感度 / 信纸这类即时事件），**不监听 `ai:reply`**，否则台词会按消息到达时间涌出，与主窗口的点击推进脱节。
- `enter_pet_mode`：退出全屏（防 issue #618 的 F11 复现路径）→ 创建或复用 pet 窗 → show + focus → 广播 `pet:shown` → `hide()` 主窗口 → 启动点击穿透轮询与 `pet:cursor` 鼠标广播（`spawn_hit_test_poll`）。已存在的窗口只改尺寸不重建，保留 Live2D 模型与输入草稿。
- `exit_pet_mode`：pet 窗隐藏保留（下次复用）、关掉设置副窗、主窗口 show + focus、给主窗口发 `pet:exited` 清 `uiStore.petMode`。
- 复用再显示时 webview 不会重新挂载，`pet:shown` 让桌宠端归零本地状态并重新播种镜像（`resetForShown` → `seedMirror`，300ms 后补播一次，规避镜像上报与窗口显示的竞态）。
- 主窗口的 `BgmLayer` 常驻不随路由卸载，所以主窗隐藏期间 BGM 不中断。

## 镜像数据流

- 上报端 `src/composables/app/usePetMirror.ts`（App.vue 里激活一次）：watch 台词 / 状态 / 角色 / 通知 / 事件队列版本号 → `invoke("pet_emit_mirror")` → Rust 存一份（`PetMirrorState`）并广播 `pet:mirror`。只在主窗口且 `uiStore.petMode` 为真时上报。
- 接收端 `components/views/PetMode.vue` 的 `applyMirror`：把镜像写进本窗独立的 game / ui / settings store。顺序敏感——**先发号再写台词**，台词渲染 watch 是 post flush，读到的必须是这一句的号。
- `pet_get_mirror` 用于播种：播种句整句 instant 复现（那是主窗口"当前显示到哪"的快照），实时镜像一律走本窗打字机。
- 反向通道三条：`pet:advance`（推进队列）、`pet:send`（发送玩家文本）、`pet:input-has-text`（草稿有无，喂主动对话的 can_deliver 门控）。
- 打字机在桌宠窗，`drained(lineId)` 是"这一句完整显示过"的唯一凭据；`lineId` 由主窗口单调发号，桌宠窗据此区分渲染的是哪一句，也据此判定本轮播完可收回。

## 台词门控（易错点）

镜像的原则是"只发主界面此刻还在显示的台词"，但 `uiStore.showCharacterLine` 在回合结束后**不会**被清掉（自由对话一轮收尾只走事件队列的状态复位，把 `currentStatus` 打回 `input`，只有剧本模式的 `script:input` 事件才真正清空台词），由此两条规则：

- `currentStatus === "input"` 恒发空串，否则桌宠会一直挂着末句不收，退出再进桌宠还会从存储的镜像里把末句重新播种出来。
- `thinking` 态要先看本轮是否已有台词上屏：刚开始思考时 store 里那份残留属于上一轮，发下去桌宠会把它当新句发号重打，表现为"思考中冒出上一轮最后一句"；本轮已经出过词的思考间隙（工具调用会让一轮生成中途再发一次 thinking）主界面仍挂着这句，要继续镜像。
- 发号侧：台词清空算一轮结束，`lastMirroredLine` 记账一起清掉。否则下一轮首句只要与上一轮末句同文就拿不到新号，桌宠会认为"这句已经在显示了"而整句丢弃。

## 几何预算（前后端成对，改一处必须同步另一处）

| 前端 `components/pet/constants.ts`               | 后端 `api/pet.rs` | 值  |
| ------------------------------------------------ | ----------------- | --- |
| `WINDOW_WIDTH_BASE`                              | `WINDOW_W`        | 264 |
| `AVATAR_BAND_BASE`                               | `AVATAR_BAND`     | 210 |
| `PET_SPECTRUM_TOP_PAD_BASE`                      | `PET_TOP_PAD`     | 26  |
| `CHAT_BAND_MIN_H_BASE`（= 盒最小高 82 + 间隙 6） | `PET_CHAT_BAND`   | 88  |

空闲态窗高 = 顶部留白 + 头像带 + 输入带预留 = 324 逻辑像素，再乘 `pet.scale`。输入框显隐不改窗口高度（预留带常驻），所以不会出现原生 resize 抖动；`CHAT_BAND_MIN_H_BASE` 与 `PET_CHAT_BAND` 一旦不等，`pet_resize` 会把布局好的高度夹掉。台词超出预留带的部分由内容带 ResizeObserver 上报 `pet_resize` 追加，顶边锚定不动，贴底时靠面板内部滚动。

## 设置同步

各窗口 store 是独立实例，设置副窗（`open_pet_settings`，470×620 逻辑像素、跟随桌宠换位）改动后广播事件，主窗口与桌宠窗各自应用（`usePetSettingsSync`；桌宠窗额外刷新动画仲裁）：`pet-scale-changed`、`pet-volume-changed`、`pet-live2d-fps-changed`、`pet-jelly-changed`、`pet-accent-changed`、`pet-panel-alpha-changed`、`background-effect-changed`。

桌宠主题色 `settings.pet.accentColor`（空串 = 跟随主界面）与背景浓度 `settings.pet.panelAlpha`（0.25–1，默认 0.84）分别由 `useAccentColor` 与 CSS 变量 `--pet-panel-alpha` 消费。桌宠窗是透明置顶窗，`backdrop-filter` 采不到桌面，面板不透明度只能靠底色 alpha 提上去。

## 平台注意

主窗口 `hide()` 之后 Chromium 会节流后台定时器，事件队列推进被冻住。Windows 在 `app/platform.rs` 的 `apply_webview2_browser_args` 里以**进程级**环境变量注入 `--disable-background-timer-throttling`、`--disable-backgrounding-occluded-windows`、`--disable-renderer-backgrounding`：必须进程级，窗口级 `additionalBrowserArgs` 会让同一用户数据目录下创建第二个 WebView2 环境直接报 `ERROR_INVALID_STATE`。非 Windows 平台没有等价注入，macOS / Linux 进桌宠后的推进行为尚未实测。

移动端这些命令是 `#[cfg(desktop)]` 空实现，桌宠模式仍限桌面。
