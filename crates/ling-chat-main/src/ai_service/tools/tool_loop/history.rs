//! 工具结果的两种加工：给本轮请求附加续写/额度/收尾提示，给长期记忆的副本做有界裁剪。

use crate::ai_service::types::LlmMessage;
use crate::utils::prompt::ReplyLengthMode;

/// 工具结果会写入角色长期记忆；限制单轮会话累计量，避免大文件/命令输出永久撑大上下文。
const MAX_PERSISTED_TOOL_RESULT_CHARS: usize = 32_000;
const MAX_PERSISTED_SINGLE_TOOL_RESULT_CHARS: usize = 12_000;
const TOOL_RESULT_TRUNCATION_MARKER: &str = "\n...[工具结果过长，长期记忆已截断]";

/// 工具轮数用满、收掉工具定义后的收尾提示：明确告知模型已无可用工具。
const FINAL_SYNTHESIS_TEXT: &str = "工具调用已达到本轮上限。请停止调用工具，基于已有工具结果直接给出最终答复；如仍有未完成事项，请明确说明。";

/// 收尾轮只返回工具调用、没有任何正文时的补救提示：明确调用未执行、已无工具可用，
/// 要求直接输出正文，避免整条回复落空触发前端报错。
const FINAL_SYNTHESIS_RETRY_PROMPT: &str = "你刚才尝试调用的工具未被执行：当前已没有可用工具。请不要再尝试调用工具，直接基于已完成的工具结果，用正文给出最终答复；如仍有未完成事项，请明确说明。";

/// TODO: 钦灵：这部分代码我会重点审查，今天困了（
/// 把一段工具循环指令写进最后一条工具结果。
fn attach_tool_note(messages: &mut [LlmMessage], key: &str, note: serde_json::Value) {
    let Some(last) = messages
        .iter_mut()
        .rev()
        .find(|message| message.role == "tool")
    else {
        return;
    };
    if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&last.content)
        && let Some(object) = value.as_object_mut()
    {
        object.insert(key.to_string(), note);
        last.content = value.to_string();
        return;
    }
    let text = note
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| note.to_string());
    last.content = format!("{}\n\n（{text}）", last.content);
}

/// 把本回合的台词额度写进最后一条工具结果；每次组装请求只调用一次。
pub(super) fn attach_line_budget(
    messages: &mut [LlmMessage],
    mode: ReplyLengthMode,
    spoken: usize,
) {
    let Some(budget) = mode.tool_turn_budget() else {
        // 自由档没有额度，但仍然要告诉模型可以不说话
        attach_tool_note(
            messages,
            "tool_continuation",
            serde_json::Value::String(mode.tool_continuation_text(spoken)),
        );
        return;
    };
    let note = format!(
        "{}这是内部限制，不要向玩家复述。",
        mode.tool_continuation_text(spoken)
    );
    attach_tool_note(
        messages,
        "line_budget",
        serde_json::json!({
            "spoken": spoken,
            "budget": budget,
            "left": budget.saturating_sub(spoken),
            "note": note,
        }),
    );
}

/// 工具轮数用满、收掉工具定义后的收尾提示，同时报一次本回合剩余的台词额度。
pub(super) fn attach_final_synthesis(
    messages: &mut [LlmMessage],
    mode: ReplyLengthMode,
    spoken: usize,
) {
    let mut text = String::from(FINAL_SYNTHESIS_TEXT);
    if let Some(budget) = mode.tool_turn_budget() {
        let left = budget.saturating_sub(spoken);
        if left == 0 {
            text.push_str("本回合的台词额度已经用完，不必再输出台词。");
        } else {
            text.push_str(&format!(
                "本回合已经说了 {spoken} 句台词，这一条最多再补 {left} 句。"
            ));
        }
    }
    attach_tool_note(messages, "final_synthesis", serde_json::Value::String(text));
}

/// 不带台词额度的通用收尾提示，供复用核心的其他调用方使用。
pub(crate) fn attach_final_synthesis_plain(messages: &mut [LlmMessage]) {
    attach_tool_note(
        messages,
        "final_synthesis",
        serde_json::Value::String(FINAL_SYNTHESIS_TEXT.to_string()),
    );
}

/// 收尾轮仍只给工具调用时的补救提示。
pub(crate) fn attach_final_synthesis_retry(messages: &mut [LlmMessage]) {
    attach_tool_note(
        messages,
        "final_synthesis",
        serde_json::Value::String(FINAL_SYNTHESIS_RETRY_PROMPT.to_string()),
    );
}

/// 写入长期记忆的副本做有界裁剪，当前请求仍用完整结果推理。
/// 保留每条 tool_call_id 与对应消息，避免破坏 provider 的工具调用配对。
pub(super) fn bounded_tool_history(
    messages: &[LlmMessage],
    persisted_chars: &mut usize,
) -> Vec<LlmMessage> {
    messages
        .iter()
        .cloned()
        .map(|mut message| {
            if message.role != "tool" {
                return message;
            }
            let remaining = MAX_PERSISTED_TOOL_RESULT_CHARS.saturating_sub(*persisted_chars);
            let limit = remaining.min(MAX_PERSISTED_SINGLE_TOOL_RESULT_CHARS);
            if message.content.chars().count() > limit {
                let marker_chars = TOOL_RESULT_TRUNCATION_MARKER.chars().count();
                if limit >= marker_chars {
                    message.content = message.content.chars().take(limit - marker_chars).collect();
                    message.content.push_str(TOOL_RESULT_TRUNCATION_MARKER);
                } else {
                    message.content = TOOL_RESULT_TRUNCATION_MARKER.chars().take(limit).collect();
                }
            }
            *persisted_chars = persisted_chars.saturating_add(message.content.chars().count());
            message
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_on_plain_text_result_is_appended_once() {
        let mut messages = vec![LlmMessage::tool_result("call_1", "纯文本结果")];
        attach_line_budget(&mut messages, ReplyLengthMode::Normal, 2);
        assert_eq!(messages[0].content.matches("这是内部限制").count(), 1);
        assert!(messages[0].content.starts_with("纯文本结果"));
    }

    #[test]
    fn note_on_json_result_becomes_field() {
        let mut messages = vec![LlmMessage::tool_result("call_1", "{\"ok\":true}")];
        attach_line_budget(&mut messages, ReplyLengthMode::Short, 1);
        let value: serde_json::Value = serde_json::from_str(&messages[0].content).unwrap();
        assert_eq!(value["line_budget"]["left"], 2);
        assert_eq!(value["ok"], true);
    }

    #[test]
    fn persisted_history_respects_turn_budget() {
        let long = "字".repeat(MAX_PERSISTED_SINGLE_TOOL_RESULT_CHARS + 10);
        let messages: Vec<_> = (0..4)
            .map(|index| LlmMessage::tool_result(format!("call_{index}"), long.clone()))
            .collect();
        let mut persisted = 0;
        let bounded = bounded_tool_history(&messages, &mut persisted);
        assert_eq!(bounded.len(), 4);
        assert!(persisted <= MAX_PERSISTED_TOOL_RESULT_CHARS);
        assert!(bounded[0].content.ends_with(TOOL_RESULT_TRUNCATION_MARKER));
    }
}
