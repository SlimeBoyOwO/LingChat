//! 导演请求与上下文快照。

use chrono::Local;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::core::tail_lines;
use crate::ai_service::types::{GameLine, LlmMessage, ToolCall};
use crate::db::entities::line::LineAttribute;

use super::{ContextMessage, ContextSection, ContextStats, DirectorContext, DirectorMessage};

pub const LINE_CHAR_LIMIT: usize = 240;
pub const ROLE_INFO_LIMIT: usize = 200;
pub const RECENT_BLOCK_LIMIT: usize = 6000;
pub const SYSTEM_CHAR_LIMIT: usize = 10000;
pub const HISTORY_CHAR_LIMIT: usize = 12000;
pub const MAX_LISTED_ROLES: usize = 12;
const PRIOR_SCRIPT_LIMIT: usize = 10;

const DIRECTOR_PERSONA: &str = "你是这场对话的导演，站在舞台之外观察现场，负责安排剧情走向。\n\
玩家会在这里告诉你想看到什么，你可以据此调整场景、氛围与角色的处境。\n\
你看得到下面列出的现场信息与最近的对话，但不要代替角色说话，也不要替玩家做决定。\n\
需要动手改舞台时调用提供的工具；每笔调用都会真的生效，素材先查 director_list_assets，不要编造文件名。\n\
只有 delivered=false 的失败可修正后重试；已投递或执行状态不明时不要重复投放。";

/// 装配好的 system：整段文本 + 分段视图 + 是否截断。
pub struct AssembledSystem {
    pub prompt: String,
    pub sections: Vec<ContextSection>,
    pub truncated: bool,
}

pub fn assemble(gs: &GameStatus, window: usize, prior_scripts: &[LlmMessage]) -> AssembledSystem {
    let mut remaining = SYSTEM_CHAR_LIMIT;
    let mut truncated = false;
    let mut sections = Vec::new();
    for (key, title) in [
        ("persona", "导演人设"),
        ("scene", "当前现场"),
        ("roles", "在场角色"),
        ("recent", "最近对话"),
        ("scripts", "最近舞台执行记录"),
    ] {
        let (content, cut) = match key {
            "persona" => (DIRECTOR_PERSONA.to_string(), false),
            "scene" => (build_scene(gs), false),
            "roles" => (build_roles(gs), false),
            "recent" => build_recent(gs, window, remaining.min(RECENT_BLOCK_LIMIT)),
            _ => (build_prior_scripts(prior_scripts, remaining), false),
        };
        truncated |= cut;
        if key == "scripts" && content.is_empty() {
            continue;
        }
        if remaining == 0 {
            truncated = true;
            continue;
        }
        let len = content.chars().count();
        let content = if len > remaining {
            truncated = true;
            truncate_chars(&content, remaining)
        } else {
            content
        };
        remaining = remaining.saturating_sub(len);
        sections.push(ContextSection {
            key: key.into(),
            title: title.into(),
            content,
        });
    }
    let prompt = sections
        .iter()
        .map(|section| section.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    AssembledSystem {
        prompt,
        sections,
        truncated,
    }
}

/// 按完整工具调用组裁剪上下文。
pub fn compose_request(
    messages: &[DirectorMessage],
    assembled: AssembledSystem,
    source: &str,
    provider: Option<String>,
    model: Option<String>,
) -> (Vec<LlmMessage>, DirectorContext) {
    let history: Vec<LlmMessage> = messages.iter().map(DirectorMessage::to_llm).collect();
    let (kept, dropped_messages) =
        trim_history(&sanitize_tool_pairing(&history), HISTORY_CHAR_LIMIT);
    let history_chars: usize = kept.iter().map(|m| m.content.chars().count()).sum();

    let mut request = Vec::with_capacity(kept.len() + 1);
    request.push(LlmMessage::system(assembled.prompt.clone()));
    request.extend(kept);

    let stats = ContextStats {
        system_chars: assembled.prompt.chars().count(),
        history_chars,
        message_count: request.len(),
        dropped_messages,
        truncated: assembled.truncated || dropped_messages > 0,
    };
    let context = DirectorContext {
        source: source.to_string(),
        built_at: Local::now().to_rfc3339(),
        provider,
        model,
        system_prompt: assembled.prompt,
        sections: assembled.sections,
        messages: request.iter().map(to_context_message).collect(),
        stats,
    };
    (request, context)
}

fn to_context_message(m: &LlmMessage) -> ContextMessage {
    ContextMessage {
        role: m.role.clone(),
        content: (!m.content.is_empty()).then(|| m.content.clone()),
        tool_calls: m.tool_calls.clone(),
        tool_call_id: m.tool_call_id.clone(),
    }
}

fn build_scene(gs: &GameStatus) -> String {
    let mode = match gs.script_status.as_ref() {
        Some(script) => format!("剧本《{}》", script.name),
        None => "自由对话".to_string(),
    };
    let time = gs
        .last_dialog_time
        .as_ref()
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "未记录".to_string());
    let scene = gs
        .current_scene_id
        .clone()
        .unwrap_or_else(|| "未选择".to_string());
    let speaker = gs
        .current_role_id
        .and_then(|id| role_label(gs, id))
        .unwrap_or_else(|| "无".to_string());
    format!(
        "【当前现场】\n模式：{mode}\n时间：{time}\n场景：{scene}\n背景：{}\n背景音乐：{}\n\
         氛围：{}\n天气：{}\n当前发言者：{speaker}",
        present_value(&gs.background),
        present_value(&gs.background_music),
        present_value(&gs.background_effect),
        present_value(&gs.weather_effect),
    )
}

fn build_roles(gs: &GameStatus) -> String {
    let mut out = String::from("【在场角色】\n");
    let name = gs.player.user_name.trim();
    let subtitle = gs.player.user_subtitle.trim();
    if name.is_empty() {
        out.push_str("玩家：未知\n");
    } else if subtitle.is_empty() {
        out.push_str(&format!("玩家：{name}\n"));
    } else {
        out.push_str(&format!("玩家：{name}（{subtitle}）\n"));
    }

    let mut ids: Vec<i32> = gs
        .present_role_ids
        .iter()
        .copied()
        .filter(|id| *id != 0)
        .collect();
    ids.sort_unstable();
    if ids.is_empty() {
        out.push_str("（暂无其他在场角色）");
        return out;
    }
    for id in ids.iter().take(MAX_LISTED_ROLES) {
        let Some(role) = gs.role_manager.get_loaded(*id) else {
            out.push_str(&format!("- #{id}（角色未加载）\n"));
            continue;
        };
        let name = role
            .display_name
            .clone()
            .unwrap_or_else(|| role.settings.ai_name.clone());
        let subtitle = role.settings.ai_subtitle.as_deref().unwrap_or("").trim();
        let info = role.settings.info.as_deref().unwrap_or("").trim();
        out.push_str(&format!("- {name}"));
        if !subtitle.is_empty() {
            out.push_str(&format!("（{subtitle}）"));
        }
        if !gs.onstage_role_ids.contains(id) {
            out.push_str("（不在舞台）");
        }
        if !info.is_empty() {
            out.push_str(&format!("：{}", truncate_chars(info, ROLE_INFO_LIMIT)));
        }
        out.push('\n');
    }
    if ids.len() > MAX_LISTED_ROLES {
        out.push_str(&format!(
            "（另有 {} 位在场角色未列出）",
            ids.len() - MAX_LISTED_ROLES
        ));
    }
    out
}

/// 从最新往回取，装不下就停在更旧的一条之前。
fn build_recent(gs: &GameStatus, window: usize, budget: usize) -> (String, bool) {
    let lines = tail_lines(gs, window);
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0usize;
    let mut truncated = false;
    for line in lines.iter().rev() {
        let text = format_line(gs, line);
        let len = text.chars().count() + 1;
        if used + len > budget {
            truncated = true;
            break;
        }
        used += len;
        kept.push(text);
    }
    kept.reverse();
    if kept.is_empty() {
        return ("【最近对话】\n（还没有对话）".to_string(), truncated);
    }
    (format!("【最近对话】\n{}", kept.join("\n")), truncated)
}

fn build_prior_scripts(prior_scripts: &[LlmMessage], budget: usize) -> String {
    if prior_scripts.is_empty() || budget == 0 {
        return String::new();
    }
    let content = prior_scripts
        .iter()
        .take(PRIOR_SCRIPT_LIMIT)
        .map(|message| message.content.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if content.is_empty() {
        String::new()
    } else {
        truncate_chars(&format!("【最近舞台执行记录】\n{content}\n"), budget)
    }
}

fn format_line(gs: &GameStatus, line: &GameLine) -> String {
    let content = truncate_chars(&line.base.content, LINE_CHAR_LIMIT);
    match line.attribute() {
        LineAttribute::Assistant => {
            let role_id = line.sender_role_id().unwrap_or(0);
            let name = role_label(gs, role_id)
                .or_else(|| line.base.display_name.clone())
                .unwrap_or_else(|| "角色".to_string());
            let emotion = line
                .base
                .predicted_emotion
                .as_deref()
                .or(line.base.original_emotion.as_deref())
                .map(|e| format!("({e})"))
                .unwrap_or_default();
            format!("[{role_id}] {name}{emotion}: {content}")
        },
        LineAttribute::User => {
            let role_id = line.sender_role_id().unwrap_or(0);
            if role_id == 0 {
                return format!("[旁白] {content}");
            }
            let name = line
                .base
                .display_name
                .clone()
                .unwrap_or_else(|| gs.player.user_name.clone());
            format!("[{role_id}] {name}: {content}")
        },
        LineAttribute::System => format!("[系统] {content}"),
        LineAttribute::Tool => format!("[工具] {content}"),
    }
}

fn role_label(gs: &GameStatus, role_id: i32) -> Option<String> {
    if role_id == 0 {
        return None;
    }
    let role = gs.role_manager.get_loaded(role_id)?;
    Some(
        role.display_name
            .clone()
            .unwrap_or_else(|| role.settings.ai_name.clone()),
    )
}

fn present_value(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        "无".to_string()
    } else {
        trimmed.to_string()
    }
}

fn truncate_chars(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        return s.to_string();
    }
    let mut out: String = s.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn message_blocks(mut messages: &[LlmMessage]) -> impl Iterator<Item = &[LlmMessage]> {
    std::iter::from_fn(move || {
        let first = messages.first()?;
        let count = if first.tool_calls.is_some() {
            1 + messages[1..]
                .iter()
                .take_while(|m| m.role == "tool")
                .count()
        } else {
            1
        };
        let (block, rest) = messages.split_at(count);
        messages = rest;
        Some(block)
    })
}

/// 仅保留结果齐全的工具调用组，排除孤立结果。
pub fn sanitize_tool_pairing(messages: &[LlmMessage]) -> Vec<LlmMessage> {
    let mut out = Vec::with_capacity(messages.len());
    for block in message_blocks(messages).filter(|block| block[0].role != "tool") {
        let Some(calls) = &block[0].tool_calls else {
            out.push(block[0].clone());
            continue;
        };
        let matches = |result: &LlmMessage, call: &ToolCall| {
            result.tool_call_id.as_deref() == Some(call.id.as_str())
        };
        if !calls.is_empty()
            && calls
                .iter()
                .all(|call| block[1..].iter().any(|result| matches(result, call)))
        {
            out.push(block[0].clone());
            out.extend(
                block[1..]
                    .iter()
                    .filter(|result| calls.iter().any(|call| matches(result, call)))
                    .cloned(),
            );
        }
    }
    out
}

/// 按整组裁剪历史，最新一组始终保留。
pub fn trim_history(messages: &[LlmMessage], budget: usize) -> (Vec<LlmMessage>, usize) {
    let blocks: Vec<_> = message_blocks(messages).collect();
    let mut total = 0;
    let mut dropped = messages.len();
    for block in blocks.into_iter().rev() {
        let len: usize = block.iter().map(|m| m.content.chars().count()).sum();
        if total + len > budget && dropped < messages.len() {
            break;
        }
        total += len;
        dropped -= block.len();
    }
    (messages[dropped..].to_vec(), dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> LlmMessage {
        LlmMessage {
            role: role.into(),
            content: content.into(),
            ..LlmMessage::user("")
        }
    }

    fn call(id: &str, name: &str) -> ToolCall {
        ToolCall {
            id: id.into(),
            type_: "function".into(),
            function: crate::ai_service::types::FunctionCall {
                name: name.into(),
                arguments: "{}".into(),
            },
        }
    }

    #[test]
    fn 孤立的工具结果不会进入请求() {
        let history = vec![
            msg("user", "你好"),
            LlmMessage::tool_result("ghost", "孤立结果"),
            msg("assistant", "在的"),
        ];
        assert_eq!(sanitize_tool_pairing(&history).len(), 2);
    }

    #[test]
    fn 缺一条结果的工具块整块丢弃() {
        let mut one = msg("assistant", "");
        one.tool_calls = Some(vec![call("a", "narration")]);
        let mut two = msg("assistant", "");
        two.tool_calls = Some(vec![call("b1", "narration"), call("b2", "music")]);
        let history = vec![
            one,
            LlmMessage::tool_result("a", "ok"),
            two,
            LlmMessage::tool_result("b1", "ok"),
            msg("user", "继续"),
        ];
        let out = sanitize_tool_pairing(&history);
        assert_eq!(out.len(), 3);
        assert_eq!(out[1].tool_call_id.as_deref(), Some("a"));
        assert_eq!(out[2].content, "继续");
    }

    #[test]
    fn 最新一块超预算也保留() {
        let history = vec![
            msg("user", &"x".repeat(50)),
            msg("assistant", &"y".repeat(50)),
        ];
        let (kept, dropped) = trim_history(&history, 1);
        assert_eq!(dropped, 1);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].role, "assistant");
    }

    #[test]
    fn 导演插播的旁白不算真实对话() {
        let line = crate::ai_service::game_system::status_ops::PromptLine::new(
            crate::utils::prompt::PromptRole::Narrator,
            "雨点砸在遮阳棚上",
        )
        .into_base();
        let game_line = crate::ai_service::types::GameLine::from_base(line, Vec::new());
        assert!(
            game_line
                .base
                .content
                .starts_with(crate::utils::prompt::NARRATION_TAG)
        );
        assert!(!crate::ai_service::game_system::auto_save::is_real_dialogue(&game_line));
    }
}
