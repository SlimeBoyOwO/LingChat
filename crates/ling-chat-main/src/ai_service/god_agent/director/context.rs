//! 导演拼接层：把「这一轮模型能看到什么」拼成一份请求与一份可视化快照。
//!
//! 只做纯计算，不碰 IO、不写库、不调工具；快照与请求是同一份数据的不同视图。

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

    for (key, title, body) in [
        ("persona", "导演人设", DIRECTOR_PERSONA.to_string()),
        ("scene", "当前现场", build_scene(gs)),
        ("roles", "在场角色", build_roles(gs)),
    ] {
        push_section(
            &mut sections,
            key,
            title,
            body,
            &mut remaining,
            &mut truncated,
        );
    }
    let (recent, cut) = build_recent(gs, window, remaining.min(RECENT_BLOCK_LIMIT));
    truncated |= cut;
    push_section(
        &mut sections,
        "recent",
        "最近对话",
        recent,
        &mut remaining,
        &mut truncated,
    );
    let prior = build_prior_scripts(prior_scripts, remaining);
    if !prior.is_empty() {
        push_section(
            &mut sections,
            "scripts",
            "最近舞台执行记录",
            prior,
            &mut remaining,
            &mut truncated,
        );
    }

    let prompt = sections
        .iter()
        .map(|s| s.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    AssembledSystem {
        prompt,
        sections,
        truncated,
    }
}

/// 先配对清洗再预算裁剪，顺序不可反。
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

fn push_section(
    sections: &mut Vec<ContextSection>,
    key: &str,
    title: &str,
    content: String,
    remaining: &mut usize,
    truncated: &mut bool,
) {
    if *remaining == 0 {
        *truncated = true;
        return;
    }
    let len = content.chars().count();
    let body = if len > *remaining {
        *truncated = true;
        let body = truncate_chars(&content, *remaining);
        *remaining = 0;
        body
    } else {
        *remaining -= len;
        content
    };
    sections.push(ContextSection {
        key: key.to_string(),
        title: title.to_string(),
        content: body,
    });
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
    let mut out = String::from("【最近舞台执行记录】\n");
    for message in prior_scripts.iter().take(PRIOR_SCRIPT_LIMIT) {
        let text = message.content.trim();
        if text.is_empty() {
            continue;
        }
        out.push_str(text);
        out.push('\n');
    }
    if out.trim_end() == "【最近舞台执行记录】" {
        return String::new();
    }
    truncate_chars(&out, budget)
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

/// 孤立的 tool 消息丢弃；带 tool_calls 的 assistant 只有全部调用都有结果才保留。
pub fn sanitize_tool_pairing(messages: &[LlmMessage]) -> Vec<LlmMessage> {
    let mut out = Vec::with_capacity(messages.len());
    let mut i = 0;
    while i < messages.len() {
        let message = &messages[i];
        if message.role == "tool" {
            i += 1;
            continue;
        }
        let Some(calls) = &message.tool_calls else {
            out.push(message.clone());
            i += 1;
            continue;
        };
        let mut j = i + 1;
        let mut results = Vec::new();
        while j < messages.len() && messages[j].role == "tool" {
            results.push(messages[j].clone());
            j += 1;
        }
        let paired = !calls.is_empty()
            && calls.iter().all(|call: &ToolCall| {
                results
                    .iter()
                    .any(|r| r.tool_call_id.as_deref() == Some(call.id.as_str()))
            });
        if paired {
            out.push(message.clone());
            out.extend(results.into_iter().filter(|r| {
                calls
                    .iter()
                    .any(|call| r.tool_call_id.as_deref() == Some(call.id.as_str()))
            }));
        }
        i = j;
    }
    out
}

/// 从最旧的整块开始丢；最新一块无条件保留，否则预算过小时一条都发不出去。
pub fn trim_history(messages: &[LlmMessage], budget: usize) -> (Vec<LlmMessage>, usize) {
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < messages.len() {
        let start = i;
        i += 1;
        if messages[start].tool_calls.is_some() {
            while i < messages.len() && messages[i].role == "tool" {
                i += 1;
            }
        }
        blocks.push((start, i));
    }
    if blocks.is_empty() {
        return (Vec::new(), 0);
    }

    let mut total = 0usize;
    let mut keep_from = blocks.len();
    for (idx, (start, end)) in blocks.iter().enumerate().rev() {
        let len: usize = messages[*start..*end]
            .iter()
            .map(|m| m.content.chars().count())
            .sum();
        if total + len > budget && keep_from < blocks.len() {
            break;
        }
        total += len;
        keep_from = idx;
    }
    let dropped: usize = blocks.iter().take(keep_from).map(|(s, e)| e - s).sum();
    (messages[blocks[keep_from].0..].to_vec(), dropped)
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
        // 播完再聊一句时旁白必须留在台词表里（A6），但它不能把周期判定的
        // 玩家轮数推快（6.1-⑥）：旁白走 PromptLine 信封，is_real_dialogue 认这个前缀。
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
