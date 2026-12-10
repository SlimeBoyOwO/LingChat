//! 所有 settings.json 存储键的字符串常量。
//!
//! 合并自原 mod.rs、proactive.rs、tts.rs 中的 keys 子模块。

// ========== LLM 连接（对应 LLM_PROVIDER / MODEL_TYPE / CHAT_API_KEY / CHAT_BASE_URL） ==========
pub const LLM_PROVIDER: &str = "llm.provider";
pub const LLM_MODEL: &str = "llm.model";
pub const LLM_API_KEY: &str = "llm.api_key";
pub const LLM_BASE_URL: &str = "llm.base_url";

// ========== LLM 多供应商管理 ==========
pub const LLM_PROVIDERS: &str = "llm.providers";
pub const LLM_CHAT_PROVIDER_ID: &str = "llm.chat_provider_id";
pub const LLM_TRANSLATE_PROVIDER_ID: &str = "llm.translate_provider_id";
/// 高级上帝 Agent（插件指定高级档的后台导演任务，如建筑蓝图）。
pub const LLM_GOD_AGENT_PROVIDER_ID: &str = "llm.god_agent_provider_id";
/// 初级上帝 Agent（多人选人、工具推荐）。
pub const LLM_GOD_AGENT_BASIC_PROVIDER_ID: &str = "llm.god_agent_basic_provider_id";
/// 中级上帝 Agent（好感度评估、记忆压缩、拍照构图、导演侧栏、后台导演任务默认档）。
pub const LLM_GOD_AGENT_MEDIUM_PROVIDER_ID: &str = "llm.god_agent_medium_provider_id";
pub const LLM_VISION_PROVIDER_ID: &str = "llm.vision_provider_id";
pub const LLM_AUDIO_PROVIDER_ID: &str = "llm.audio_provider_id";
/// 默认生图供应商（指向 `IMAGE_PROVIDERS` 里的条目）。
pub const LLM_IMAGE_PROVIDER_ID: &str = "llm.image_provider_id";

// ========== 生图供应商 ==========
pub const IMAGE_PROVIDERS: &str = "image.providers";
pub const IMAGE_PHOTOGRAPHY: &str = "image.photography";

// ========== 智能音乐（时段音乐、场景/天气/粒子音效绑定、选曲 Agent） ==========
pub const MUSIC_SMART: &str = "music.smart";

// ========== 上帝 Agent 分级深度思考 ==========
pub const GOD_AGENT_BASIC_THINKING: &str = "god_agent.basic_thinking";
pub const GOD_AGENT_MEDIUM_THINKING: &str = "god_agent.medium_thinking";
pub const GOD_AGENT_ADVANCED_THINKING: &str = "god_agent.advanced_thinking";

/// Codex 模型目录的固定客户端版本，按提供商 ID 保存。
pub const CODEX_CLIENT_VERSIONS: &str = "codex.client_versions";

// ========== LLM 生成参数（对应 TEMPERATURE / TOP_P / ENABLE_THINKING） ==========
pub const LLM_TEMPERATURE: &str = "llm.temperature";
pub const LLM_TOP_P: &str = "llm.top_p";
pub const LLM_ENABLE_THINKING: &str = "llm.enable_thinking";

// ========== LLM 高级选项 ==========
pub const LLM_OUTPUT_SEC_LANG: &str = "llm.output_sec_lang";
pub const CONSUMERS: &str = "llm.consumers";
pub const LLM_NO_EMOTION_LIMIT: &str = "llm.no_emotion_limit_prompt";
pub const LLM_TIMEOUT_SECS: &str = "llm.timeout_secs";
/// 图片超过端点大小限制时是否自动压缩后再发送（作用于所有携带图片的 LLM 请求；
/// 关闭后不再做该检查，超限图片将按原样直发，可能被服务端拒绝）。
pub const LLM_AUTO_COMPRESS_IMAGE: &str = "llm.auto_compress_image";
/// 是否在 LLM 请求体注入 `prompt_cache_key`（值为当前存档 ID），供网关侧提示缓存分组。
pub const LLM_PROMPT_CACHE_KEY: &str = "llm.prompt_cache_key";
/// 是否在 LLM 请求头注入 `X-Session-ID`（值为当前存档 ID），供网关侧会话亲和路由。
pub const LLM_SESSION_HEADER: &str = "llm.session_header";

// ========== 翻译（对应 TRANSLATE_LLM_PROVIDER / TRANSLATE_MODEL / TRANSLATE_API_KEY / TRANSLATE_BASE_URL） ==========
pub const TRANSLATE_PROVIDER: &str = "translate.provider";
pub const TRANSLATE_MODEL: &str = "translate.model";
pub const TRANSLATE_API_KEY: &str = "translate.api_key";
pub const TRANSLATE_BASE_URL: &str = "translate.base_url";
pub const TRANSLATE_ENABLE: &str = "translate.enable";

// ========== 对话增强 ==========
pub const ENABLE_TIME_SENSE: &str = "features.enable_time_sense";
pub const ENABLE_EMOTION_CLASSIFIER: &str = "features.enable_emotion_classifier";
/// 游戏虚拟时钟：是否跟随设备真实时间（关闭后才允许自定义基准/固定）。
pub const CLOCK_USE_REAL_TIME: &str = "clock.use_real_time";
/// 真实时间关闭时：时间是否钉死在基准值不流逝。
pub const CLOCK_FIXED: &str = "clock.fixed";
/// 自定义基准时刻（epoch 毫秒；0 = 未设，按当前时间）。
pub const CLOCK_BASE_MS: &str = "clock.base_ms";
/// 基准生效那一刻的真实时间（epoch 毫秒），用于不固定模式的流逝叠加。
pub const CLOCK_ANCHOR_MS: &str = "clock.anchor_ms";
/// 天气工具的手动城市（最高优先级；填写后 AI 即可感知该城市天气）
pub const WEATHER_CITY: &str = "features.weather_city";
/// 今日首次对话时是否注入天气提醒（剧本模式/编辑器试玩从不注入）。
/// 默认关闭：平时天气只由模型按需调用 query_weather 感知，不做任何主动注入。
pub const WEATHER_FIRST_TALK: &str = "features.weather_first_talk";
/// 自动同步现实天气到天气特效层（需配合 WEATHER_CITY；手动或 AI 切换天气特效时自动关闭）。
pub const WEATHER_AUTO_SYNC: &str = "features.weather_auto_sync";

// ========== 自动存档 ==========
pub const AUTO_SAVE_ENABLED: &str = "features.auto_save_enabled";
pub const AUTO_SAVE_INTERVAL_SECS: &str = "features.auto_save_interval_secs";

// ========== 功能开关（记忆系统） ==========
pub const USE_PERSISTENT_MEMORY: &str = "features.use_persistent_memory";
pub const MEMORY_RAG_ENABLED: &str = "features.memory_rag_enabled";
pub const MEMORY_RAG_TIMEOUT_MS: &str = "features.memory_rag_timeout_ms";
pub const MEMORY_UPDATE_INTERVAL: &str = "features.memory_update_interval";
pub const MEMORY_RECENT_WINDOW: &str = "features.memory_recent_window";
/// 上下文窗口内没有 user 消息时，是否在裁切后的首条 assistant 前注入一条 user「继续」。
/// 兼容 Gemini 等要求首条消息为 user 的 provider。
pub const MEMORY_INJECT_CONTINUE_USER: &str = "features.memory_inject_continue_user";

// ========== 记忆段长度上限（字符数，0 = 不截断） ==========
pub const MEMORY_SHORT_TERM_MAX_CHARS: &str = "features.memory_short_term_max_chars";
pub const MEMORY_LONG_TERM_MAX_CHARS: &str = "features.memory_long_term_max_chars";
pub const MEMORY_USER_INFO_MAX_CHARS: &str = "features.memory_user_info_max_chars";
pub const MEMORY_PROMISES_MAX_CHARS: &str = "features.memory_promises_max_chars";

// ========== TTS 本地引擎 ==========
pub const ENABLE_LOCAL_TTS: &str = "features.enable_local_tts";

// ========== TTS 适配器后端 URL ==========
pub const SIMPLE_VITS_API_URL: &str = "tts.simple_vits_api_url";
pub const BV2_API_URL: &str = "tts.bv2_api_url";
pub const GSV_API_URL: &str = "tts.gsv_api_url";
pub const SBV2_API_URL: &str = "tts.sbv2_api_url";
pub const SBV2API_API_URL: &str = "tts.sbv2api_api_url";
pub const AIVIS_API_URL: &str = "tts.aivis_api_url";
pub const AIVIS_API_KEY: &str = "tts.aivis_api_key";
pub const INDEXTTS_API_URL: &str = "tts.indextts_api_url";

// ========== TTS Fish Audio S2 ==========
pub const FISH_S2_API_URL: &str = "tts.fish_s2_api_url";
pub const FISH_S2_VOICE: &str = "tts.fish_s2_voice";

// ========== TTS OpenTTS ==========
pub const OPENTTS_API_URL: &str = "tts.opentts_api_url";
pub const OPENTTS_API_KEY: &str = "tts.opentts_api_key";
pub const OPENTTS_MODEL: &str = "tts.opentts_model";
pub const OPENTTS_VOICE: &str = "tts.opentts_voice";

// ========== TTS MiniMax ==========
pub const MINIMAX_TTS_API_URL: &str = "tts.minimax_tts_api_url";
pub const MINIMAX_TTS_API_KEY: &str = "tts.minimax_tts_api_key";
pub const MINIMAX_TTS_REUSE_LLM: &str = "tts.minimax_tts_reuse_llm";
pub const MINIMAX_TTS_MODEL: &str = "tts.minimax_tts_model";
pub const MINIMAX_TTS_VOICE: &str = "tts.minimax_tts_voice";
pub const MINIMAX_TTS_SPEED: &str = "tts.minimax_tts_speed";
pub const MINIMAX_TTS_VOL: &str = "tts.minimax_tts_vol";
pub const MINIMAX_TTS_PITCH: &str = "tts.minimax_tts_pitch";
pub const MINIMAX_TTS_EMOTION: &str = "tts.minimax_tts_emotion";
pub const MINIMAX_TTS_VOICES: &str = "tts.minimax_tts_voices";

// ========== TTS 音频参数 ==========
pub const TTS_AUDIO_FORMAT: &str = "tts.audio_format";
pub const VOICE_LANG: &str = "tts.voice_lang";

// ========== TTS 云端语音克隆(CosyVoice) ==========
pub const COSYVOICE_API_KEY: &str = "tts.cosyvoice_api_key";
pub const COSYVOICE_MODELS: &str = "tts.cosyvoice_models";
pub const COSYVOICE_VOICES: &str = "tts.cosyvoice_voices";

// ========== 主动对话系统 ==========
pub const ENABLE_PROACTIVE_SYSTEM: &str = "ENABLE_PROACTIVE_SYSTEM";
pub const MAX_PROACTIVE_TIMES: &str = "MAX_PROACTIVE_TIMES";
/// 两次主动对话之间的期望间隔（分钟），用于反推兴趣值的增长随机范围。
pub const PROACTIVE_EXPECTED_INTERVAL_MINUTES: &str = "PROACTIVE_EXPECTED_INTERVAL_MINUTES";
// 旧的视觉模型独立配置键已废弃，视觉模型统一到大模型管理中配置；
// 这些常量仅保留给迁移逻辑读取旧配置使用。
pub const VD_API_KEY: &str = "VD_API_KEY";
pub const VD_BASE_URL: &str = "VD_BASE_URL";
pub const VD_MODEL: &str = "VD_MODEL";
pub const ENABLE_VISUAL_PRECEPTION: &str = "ENABLE_VISUAL_PRECEPTION";
pub const SCREEN_WEIGHT: &str = "SCREEN_WEIGHT";
pub const ENABLE_TOPIC_CREATER: &str = "ENABLE_TOPIC_CREATER";
pub const TOPIC_WEIGHT: &str = "TOPIC_WEIGHT";
pub const ENABLE_TODO_PRECEPTION: &str = "ENABLE_TODO_PRECEPTION";
pub const TODO_WEIGHT: &str = "TODO_WEIGHT";
pub const ENABLE_SCHEDULE_REMINDER: &str = "ENABLE_SCHEDULE_REMINDER";
pub const ENABLE_IMPORTANT_DAY_REMINDER: &str = "ENABLE_IMPORTANT_DAY_REMINDER";
/// 日程到点提醒是否无视主动对话总开关，强制送达。
pub const FORCE_SCHEDULE_REMINDER: &str = "FORCE_SCHEDULE_REMINDER";
/// 待办截止提醒是否无视主动对话总开关，强制送达。
pub const FORCE_TODO_REMINDER: &str = "FORCE_TODO_REMINDER";
/// 待办截止提醒的方式："role" 角色开口 / "toast" 系统通知。
pub const TODO_REMINDER_STYLE: &str = "TODO_REMINDER_STYLE";

// ========== 上帝 Agent（God Agent）多人对话 ==========
pub const GOD_AGENT_MAX_CONSECUTIVE_NPC: &str = "god_agent.max_consecutive_npc";
pub const GOD_AGENT_RECENT_WINDOW: &str = "god_agent.recent_window";
/// 好感度评估间隔（每累计多少段真实对话评估一次）。
pub const GOD_AGENT_AFFECTION_EVAL_INTERVAL: &str = "god_agent.affection_eval_interval";

// ========== 好感度（Affection） ==========
/// 好感度系统总开关（默认开启）：关闭后上帝 Agent 不再评估情感、不写情感状态旁白，
/// 前端好感度面板隐藏。
pub const AFFECTION_ENABLED: &str = "affection.enabled";

// ========== Skill Agent（剧本编辑器 AI 助手） ==========
/// Skill Agent 使用的 LLM provider ID；空表示跟随聊天主 LLM。
pub const AGENT_PROVIDER_ID: &str = "agent.provider_id";
/// Skill Agent 文件操作沙箱根目录；空表示默认 data/。
pub const AGENT_SANDBOX_DIR: &str = "agent.sandbox_dir";
/// execute_command 是否自动审批（无需用户确认）。
pub const AGENT_AUTO_APPROVE_COMMANDS: &str = "agent.auto_approve_commands";
/// 是否允许文件工具访问沙箱之外的任意路径。
pub const AGENT_ALLOW_ANY_PATH: &str = "agent.allow_any_path";
/// 单次对话的工具调用轮数上限。
pub const AGENT_MAX_TOOL_ROUNDS: &str = "agent.max_tool_rounds";
/// 自定义系统提示（可覆盖内置默认提示；技能列表与剧本上下文始终追加）。
pub const AGENT_SYSTEM_PROMPT: &str = "agent.system_prompt";
/// 思考模式覆盖；未设置表示跟随 provider 默认（独立于主对话 LLM 设置）。
pub const AGENT_ENABLE_THINKING: &str = "agent.enable_thinking";

// ========== 创意工坊 ==========
/// GitHub Personal Access Token（可选，用于 GraphQL 获取 upvote 数）
pub const GITHUB_TOKEN: &str = "workshop.github_token";

// ========== 日志 ==========
/// 是否启用文件日志记录
pub const LOG_ENABLE: &str = "log.enable";
/// 日志文件保留天数（超过此天数的旧日志在启动时自动清理）
pub const LOG_RETENTION_DAYS: &str = "log.retention_days";
/// 是否把每次 LLM 调用的请求与回复写入文件（一次调用一个 JSON，默认关闭）
pub const LOG_LLM_CALL_LOG: &str = "log.llm_call_log";
/// 是否开启 genai SDK 的调试日志（请求/响应细节，默认关闭）
pub const LOG_GENAI_DEBUG: &str = "log.genai_debug";

// ========== 本地 TTS 推理设备 ==========
/// 本地 TTS 推理硬件设备："cpu" | "gpu" | "npu" | "device:<id>"（Windows DirectML）
pub const LOCAL_TTS_DEVICE: &str = "features.local_tts_device";

// ========== 显示（HDR 模式，仅 Windows） ==========
/// 是否启用 HDR 模式：开启时不强制 WebView2 色彩配置（自动适配 HDR），关闭时强制线性 sRGB。
#[cfg(target_os = "windows")]
pub const HDR_MODE_ENABLED: &str = "display.hdr_mode_enabled";

// ========== 界面与显示 ==========
/// 是否关闭首次启动的开屏动画（LoadingTransition 猫爪加载动画）。
pub const DISABLE_SPLASH_ANIMATION: &str = "display.disable_splash_animation";
// ========== 投屏（Screen Cast） ==========
/// 是否启用投屏：启动时自动打开投屏窗口并开启串流服务。
pub const CAST_ENABLED: &str = "cast.enabled";
/// 投屏 MJPEG 服务端口。
pub const CAST_PORT: &str = "cast.port";
/// 串流帧率（1–30）。
pub const CAST_FPS: &str = "cast.fps";
/// JPEG 质量（1–100）。
pub const CAST_QUALITY: &str = "cast.quality";
/// 串流默认输出宽度（0 = 跟随投屏窗口当前尺寸）。
pub const CAST_WIDTH: &str = "cast.width";
/// 串流默认输出高度（0 = 跟随投屏窗口当前尺寸）。
pub const CAST_HEIGHT: &str = "cast.height";
/// vivid 色彩增强（复刻 cast_sender.py 的 --vivid：饱和度 ×1.4 + 对比度 ×1.15）。
pub const CAST_VIVID: &str = "cast.vivid";
/// 投屏角色缩放倍率（1.0 = 原始大小）。
pub const CAST_CHAR_SCALE: &str = "cast.char_scale";
/// 投屏角色水平偏移（像素，正值右移）。
pub const CAST_CHAR_OFFSET_X: &str = "cast.char_offset_x";
/// 投屏角色垂直偏移（像素，正值下移）。
pub const CAST_CHAR_OFFSET_Y: &str = "cast.char_offset_y";
/// 投屏对话框宽度百分比（GameDialog 内部容器宽度，100 = 无两侧留白）。
pub const CAST_DIALOG_WIDTH: &str = "cast.dialog_width";
/// 投屏对话框整体高度（占窗口高度百分比）。
pub const CAST_DIALOG_HEIGHT: &str = "cast.dialog_height";
/// 投屏对话框字体大小（px，默认 20 = 与主界面 text-xl 一致）。
pub const CAST_DIALOG_FONT_SIZE: &str = "cast.dialog_font_size";
/// 投屏对话框背景色透明度（0–100，默认 70 = 复刻主界面 0.7 的渐变）。
pub const CAST_DIALOG_BG_OPACITY: &str = "cast.dialog_bg_opacity";
/// 投屏隐藏对话框（默认 false）：开启后对话层整层 display:none，只保留背景与角色舞台。
pub const CAST_DIALOG_HIDDEN: &str = "cast.dialog_hidden";
