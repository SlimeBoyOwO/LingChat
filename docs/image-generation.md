# 图片生成

在「高级设置 → 大模型管理」的统一模型列表中添加生图模型，列表按大模型、生图模型、视觉和音频模型分组，默认生图供应商在底部角色区选择。同一协议可以保存多套端点和模型。「测试」读取模型目录，不会生成图片。生图配置与大模型配置一起保存在 settings.json（`image.providers`、`image.photography`，默认供应商为角色 `llm.image_provider_id`），不再写入 `tool_settings.toml`。

「背景 → AI 生成背景」使用默认供应商，只需填写本次图片的描述、参考图和可选的负向提示词。背景窗口和工具包设置都可跳转到供应商管理。聊天工具 `generate_image` 使用相同默认项，工具权限仍在工具配置中管理。导演摄影沿用 NovelAI 的拍摄能力，拍摄时需将 NovelAI 配置设为默认。

## 代码结构

图片生成沿用 LLM 模块的供应商接口和工厂结构：

- `provider.rs` 定义 `ImageProvider`，统一模型发现、配置校验、提示词能力与生成接口。
- `factory.rs` 根据配置创建供应商；`providers/codex.rs`、`providers/openai.rs`、`providers/novelai.rs` 分别处理认证和协议。
- `catalog.rs` 管理目录缓存，网络请求不持有缓存锁；`http.rs` 负责地址校验、响应大小限制和兼容图片响应读取。
- `mod.rs` 编排生成、图片校验、保存与场景注册。界面和聊天工具均调用这条流程；负向提示词参数由适配器声明，单次覆盖只修改适配器的配置副本。

工具名称、说明和分组标题注册到各语言的 `ui.toolCalls` 词条，使用既有的统一查找逻辑。

## 供应商与模型

- 默认使用 Codex 订阅，复用“大模型管理”的登录状态及刷新流程，不需要再填写 API Key。
- 可选择 OpenAI compatible，填写支持图片生成的兼容服务基础地址及凭据。聊天或视觉配置不会自动加入生图供应商列表；图片理解能力不代表服务提供生图接口。生图模型独立于聊天模型，不会覆盖聊天模型配置。
- 模型候选来自在线目录，没有内置图片模型列表。Codex 使用官方公开图片模型目录；公开候选不等于订阅账号已获得调用权限，实际以生成接口回执为准。
- 兼容供应商使用自身的 models 接口。供应商返回图像输出能力时按能力筛选；未提供能力信息时按名称展示图片模型候选，要求用户明确选择。匹配不到时不混入聊天模型，可直接手动填写模型编号。手动指定模型的生成请求不依赖模型目录成功。
- 模型目录成功结果在进程内缓存。刷新失败只保留上次真实获取的结果并显示提示；没有成功缓存时报告错误。自定义目录支持 JSON 的 data/models 数组。公开目录不会接收 Codex 登录凭据；兼容服务的 API Key 仅发送到自身同源目录。
- 模型留空时选择在线目录的首个候选；明确选择的模型不会被静默替换。尺寸、质量、超时与自定义模型目录可以在更多选项里设置。

## NovelAI

供应商中可以选择 NovelAI，使用独立的 Persistent API Token、接口地址和参数，不会复用或覆盖 OpenAI 兼容服务的密钥。默认供应商仍为 Codex。

NovelAI 的模型编号从官方当前网页发布的模型定义中读取，不执行网页脚本，也不维护固定模型名单。刷新会重新发现网页当前资源地址，解析模型编号、参数版本及流式能力；公开页面和脚本不接收令牌。支持自定义模型目录与手动填写模型编号。

高级设置可修改宽高、采样步数、CFG、采样器、种子、负面提示词、参考图强度、传输方式及附加 JSON 参数。自动传输根据在线模型信息选择 JSON/ZIP 或 SSE；流式响应必须包含最终图片事件，失败或中断不会把预览图保存为最终结果。ZIP 只在内存中读取图片，不按归档内路径解压到文件系统。

准确参考（Precise Reference）只供摄影 Agent 使用：宿主读取角色立绘并预处理后写入 director_reference_* 字段，参考类型、强度和保真度在高级设置中调整，详见 `生图摄影功能.md`。

NovelAI 参数优先使用在线发现的协议信息，也可用附加 JSON 显式覆盖协议参数，适配自定义接口或后续扩展。当前功能每次只生成一张图片。

选择 NovelAI 后，生成窗口提供正向 tags 和负向 tags（Undesired Content）。按英文逗号分隔标签，主体与重要特征靠前，再补充构图、环境和风格；输入中的权重语法原样传递，不强制改写或拼接预设 tags。负向内容同时发送到 negative_prompt 和 v4_negative_prompt 的基础描述。宿主内部（目前只有导演摄影）可以附带逐角色提示词，写入 v4_prompt 与 v4_negative_prompt 的 char_captions 以及 characterPrompts，界面和聊天工具不能传入。新建的 NovelAI 配置预置一组常用负向 tags（低画质、伪影、多视图、水印、签名、文字、肢体错误等），已保存的配置保持原值。

generate_image 的工具定义会随当前供应商更新：NovelAI 使用 tags 说明，并提供可选 negative_prompt。省略时使用保存的负向 tags；传空字符串可仅在本次清空，覆盖值不写回默认配置。其他供应商继续使用自然语言图片描述。

## 生成结果

界面和工具共用生成、认证、模型发现、响应校验及保存流程。支持接口返回 Base64 或图片 URL；下载 URL 时不转发生成接口凭据。结果必须能解码为图片，并在大小及分辨率限制内，随后转换为 PNG，以独立文件名保存到背景目录并注册场景。生成失败不会创建空场景或覆盖已有图片。

界面可选择生成后切换背景。聊天工具通过 prompt、可选 name 和 apply_background 参数调用；供应商、模型、端点、凭据及保存路径都不允许由聊天工具参数覆盖。工具执行超时来自生图配置，避免被普通工具默认的两秒超时中断。

背景窗口还支持上传参考图片。OpenAI 兼容接口使用标准 images/edits multipart 请求；Codex 使用订阅图片编辑协议；NovelAI 使用 img2img，并将参考图适配到请求画布尺寸。参考图不写入配置，聊天工具不能通过参数读取任意本地文件。

生成接口不自动重试，避免不确定的网络错误导致重复扣费；同一时刻仅允许一个生成请求。图片生成完成后广播 image-generation:completed，背景页面据此更新列表。

## 场景切换的工具检索

场景切换补充“帮我切换背景”“切换到已有场景”“切换到夜晚”“把背景换成游乐园”四条示例问句，覆盖用户对已有背景的常见表达。

检索继续由现有 Tool RAG 计算问句相似度、排序并更新角色的激活缓存，权限和分数阈值沿用原流程。英文工具名与中文示例问句可能语义不接近，`tool_search` 的现有说明要求使用自然语言描述任务；本功能通过补充示例问句改善召回，不添加按名称提前返回或独立索引。`tool_rag.rs` 在本 PR 中没有改动。

协议参考：[OpenAI Image generation](https://developers.openai.com/api/docs/guides/image-generation)、[NovelAI Image API](https://image.novelai.net/docs/index.html)、[NovelAI 模型说明](https://docs.novelai.net/en/image/models/)、[Tagging](https://docs.novelai.net/en/image/tags/)、[Undesired Content](https://docs.novelai.net/en/image/undesiredcontent/)；Codex 订阅独立图片接口参考现有 astrbot_plugin_codex_provider 的实现。
