# MiniMax TTS

角色 TTS 类型 `minimaxtts`：同步语音合成（`/v1/t2a_v2`）、音色在线列表、自定义音色复刻、按对话情绪控制语气。

## 快速开始

1. TTS 设置页 →「MiniMax TTS 自定义音色」：打开「复用对话模型的 MiniMax 供应商」，或填写 API Key。
2. 角色 → 语音 → TTS 类型选「MiniMax TTS」，音色从下拉里选（留空用全局默认音色）。
3. 模型、默认音色、语速、音量、音调、情绪在「高级设置 → 全部设置 → TTS 配置 → 适配器 URL」里调。

聊天语音链路在启动时读取 TTS 配置，改完适配器设置要重启才生效；角色语音试听是现读配置的，可以马上试。

## 全局设置

| 键                          | 默认值                   | 说明                                                                      |
| --------------------------- | ------------------------ | ------------------------------------------------------------------------- |
| `tts.minimax_tts_reuse_llm` | false                    | 复用对话模型的 MiniMax 供应商：密钥取 LLM 供应商配置，站点跟随其 base_url |
| `tts.minimax_tts_api_url`   | `https://api.minimax.cn` | 站点根地址，接口路径 `/v1/t2a_v2`                                         |
| `tts.minimax_tts_api_key`   | 空                       | API 密钥；开启复用后不生效                                                |
| `tts.minimax_tts_model`     | `speech-2.8-hd`          | 合成模型                                                                  |
| `tts.minimax_tts_voice`     | `male-qn-qingse`         | 默认音色 ID                                                               |
| `tts.minimax_tts_speed`     | 1                        | 语速 0.5–2                                                                |
| `tts.minimax_tts_vol`       | 1                        | 音量 0–10                                                                 |
| `tts.minimax_tts_pitch`     | 0                        | 音调 -12–12                                                               |
| `tts.minimax_tts_emotion`   | `auto`                   | 情绪，见下文                                                              |

复用时优先取「对话模型」角色指向的 MiniMax 供应商，它不是 MiniMax 时取第一个填了密钥的 MiniMax 供应商；
base_url 取不到站点时保留 TTS 自己的接口地址。

## 音色

- 角色面板的音色下拉来自 `POST /v1/get_voice`（系统音色、克隆音色、生成音色），打开语音页时拉取；拉取失败时退回手填。
- 复刻音色要首次正式合成后才会出现在云端列表里，所以本地另记一份（`tts.minimax_tts_voices`）。

## 自定义音色复刻

TTS 设置页的「复刻音色」表单：

1. 填音色 ID：8–256 位，首字符为英文字母，仅含字母、数字、`-`、`_`，末位不能是 `-` 或 `_`，不能与已有 ID 重复。
2. 选语音样本：mp3 / m4a / wav，10 秒–5 分钟，不超过 20MB，单人清晰说话、无背景音乐或噪音。
3. 提交后后端先 `POST /v1/files/upload`（`purpose=voice_clone`）拿 `file_id`，再 `POST /v1/voice_clone`。

复刻需要先完成个人或企业认证；7 天内没有正式调用过的音色会被回收。列表里可以试听和删除（删除调 `POST /v1/delete_voice`）。

## 情绪控制

| 设置值                                                                                            | 行为                               |
| ------------------------------------------------------------------------------------------------- | ---------------------------------- |
| `auto`（默认）                                                                                    | 按每句台词的【情绪】标签映射       |
| 留空                                                                                              | 不下发 `emotion`，由模型按文本匹配 |
| `happy` / `sad` / `angry` / `fearful` / `disgusted` / `surprised` / `calm` / `fluent` / `whisper` | 固定情绪                           |

标签映射：高兴、兴奋、心动、情动、调皮、害羞、自信 → `happy`；惊讶、慌张 → `surprised`；害怕、紧张、担心 → `fearful`；
哭泣、无奈、尴尬、无语、难为情 → `sad`；生气 → `angry`；厌恶 → `disgusted`；平静、正常、认真、中立 → `calm`；
认不出的标签不指定。

`fluent` 与 `whisper` 只有 speech-2.6 系列支持，其他模型上会被忽略并退回自动匹配。

speech-2.8 模型还支持文本内语气词标签（`(laughs)`、`(sighs)` 等），文本里有就会原样透传。

## 合成请求

- `POST {api_url}/v1/t2a_v2`，Bearer 鉴权，非流式。
- `voice_setting`：`voice_id`、`speed`、`vol`、`pitch`、`emotion`（按上表）。
- `audio_setting`：采样率 32000、单声道；格式取全局「音频文件格式」，不是 mp3 / wav / flac 时回退 mp3，缓存文件扩展名随之调整。
- `language_boost`：语音语言为中 / 英 / 日 / 韩时分别传 `Chinese` / `English` / `Japanese` / `Korean`，其余语言不传。
- 音频是 `data.audio` 的 hex 字符串；HTTP 200 也可能带非 0 的 `base_resp.status_code`，两者都要检查。

## 实现位置

- 适配器与接口客户端：`crates/ling-chat-main/src/ai_service/tts/adapters/minimax_tts.rs`
- 命令：`crates/ling-chat-main/src/ai_service/tts/minimax/commands.rs`（配置状态、音色列表、复刻、删除、试听）
- 配置：`crates/ling-chat-main/src/config/tts.rs`（含复用解析），配置树 `config/tree.rs`
- 前端：`src/api/services/tts/tts-minimax.ts`、`SettingsTts.vue`、角色语音字段 `character-info/fields.ts`

## 协议依据

- [同步语音合成](https://platform.minimax.cn/docs/api-reference/speech-t2a-http)
- [查询可用音色 ID](https://platform.minimax.cn/docs/api-reference/voice-management-get)
- [音色快速复刻](https://platform.minimax.cn/docs/api-reference/voice-cloning-clone)
- [系统音色列表](https://platform.minimax.cn/docs/faq/system-voice-id)
