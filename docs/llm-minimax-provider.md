# MiniMax 对话供应商

MiniMax 走 Anthropic 兼容通道（`{base}/messages`），支持模型在线发现与推理强度档位。

## 配置

大模型管理 → 添加 / 编辑模型，供应商类型选 MiniMax。

| 字段     | 说明                                                                                       |
| -------- | ------------------------------------------------------------------------------------------ |
| API 地址 | 默认 `https://api.minimaxi.com/anthropic/v1`，国内站 `https://api.minimax.cn/anthropic/v1` |
| API 密钥 | MiniMax API Key                                                                            |
| 模型名称 | 旁边有刷新按钮；拉取成功后变成下拉                                                         |
| 推理深度 | 按模型声明的档位显示：low / medium / high / xhigh / max                                    |
| 开启思考 | 开启时请求带 `thinking: { type: "adaptive" }`                                              |

## 模型发现

每次点刷新都从模型列表接口拉取，不在本地维护清单：

- Anthropic 兼容通道：`GET {base}/models`，`x-api-key` 鉴权；base 以 `/anthropic` 结尾时补 `/v1`。
- OpenAI 兼容通道（base 以 `/v1` 结尾）：`GET {base}/models`，Bearer 鉴权。
- 分页：Anthropic 通道带 `limit`，`has_more` 为真时用 `last_id` 作为 `after_id` 继续翻。

接口不返回模型能力，推理深度档位按协议取值统一上报。

## 推理强度

- 档位通过 `output_config.effort` 下发，只接受 low / medium / high / xhigh / max；不合法的值不下发（服务端默认 max）。
- 档位不受「开启思考」开关限制：MiniMax-M4 与 M3.1-Flash 强制思考，只能靠调低档位减少耗时与 token。
- 思考关闭时不发 `thinking` 字段；`disabled` 会让 M4 返回 400。
- MiniMax-M3 不支持调档，该字段会被忽略。

这两项由 `extra_body` 注入：genai 按 Claude 模型名推断能力，认不出 MiniMax 家族，`reasoning_effort` 只会落成 legacy `thinking.budget_tokens`。

## 实现位置

- 模型发现：`crates/ling-chat-main/src/ai_service/llm/providers/minimax_models.rs`
- 推理强度注入：`crates/ling-chat-main/src/ai_service/llm/providers/genai_provider.rs` 的 `build_chat_options`
- 面板：`src/components/settings/llm-providers/LlmProviderPanel.vue`

## 协议依据

- [Anthropic 兼容接口](https://platform.minimax.cn/docs/api-reference/text-anthropic-api)
- [文本生成指南](https://platform.minimax.cn/docs/guides/text-generation)
