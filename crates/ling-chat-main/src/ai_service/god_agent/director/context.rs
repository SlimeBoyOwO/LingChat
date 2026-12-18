//! 导演的现场感知：装配 system、拼请求与上下文快照，不参与运行与落库。

use chrono::Local;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::core::tail_lines;
use crate::ai_service::types::{GameLine, LlmMessage};
use crate::db::entities::line::LineAttribute;

use super::core::DirectorAgent;
use super::{ContextMessage, ContextSection, ContextStats, DirectorContext, DirectorMessage};

/// 导演人设。写死在代码里，本期不进 prompts 目录。
const DIRECTOR_PERSONA: &str = "你是这场对话的导演，站在舞台之外观察现场，负责安排剧情走向。\n\
玩家会在这里告诉你想看到什么，你可以据此调整场景、氛围与角色的处境。\n\
需要时你可以用工具插入旁白、提供玩家选项或播放背景音乐。\n

核心原则：\n\
1. 玩家输入类事件如 input choice, 后面一定要跟上 ai_dialogue 事件，不能连续出现两次玩家输入。\n\
2. 竟可能使用简单的事件如旁白，choice 和 ai_dialogue，这种基础事件。除非有明确需求否则不要用影响较大的事件。\n\
3. 影响较大的事件诸如：show_character, hide_character, 切换背景（除非说了要去什么地方），切换天气or粒子等。这些事件在没有明确要求下尽量少用。\n
4. 对于变量，无特殊需求也不需要使用。当你需要使用分支的时候可以用这个。\n\
5. 最后一个事件永远不要是 input 或者 choice！因为你安排的剧情事件结束之后会默认回到 input 状态。推荐以 ai_dialogue 事件或 narration 收尾。
6. 每次安排的剧情小而简即可，不要一次安排太多，推荐剧情中安排ai与主角的两轮对话为止。\n\
7. 尽管有最大工具调用限制，尽可能不要为了凑上限而使用工具。每次结束剧本安排都做个小总结与玩家互动。

额外工具，仅必要的时候使用：\n\
1. 当前现场会显示背景音乐。按氛围选曲时用 search_music 查找候选，确定曲名后用 play_music 播放。\n\
2. 需要环境音时，先用 search_ambient 查找候选，再用 set_ambient 播放；停止指定或全部环境音时传 stop。\n\
3. 需要换地点时，先用 search_scenes 查找场景，再用 set_scene 切换。\n\
4. 想改变天气或氛围粒子时，用 set_weather 设置天气层、set_particle 设置粒子层；可用值以工具说明为准，None 清除对应层。\n\
5. 需要角色上场或退场时用 show_character / hide_character，可传 role_id 或角色名；上场按加入场景流程补齐人设与现场信息，退场会移出场景，主角不能退场。\n\
6. 要让在场角色发言，用角色名旁的 ID 调用 ai_dialogue，只给演绎提示，不替 AI 决定一定要说什么。\n\
7. 你的事件结束的时候会自动进入 free_dialogue。 因此无特殊情况不需要用 free_dialogue。\n

事件说明：
1. input_choice 事件最好只提供 1~3 个选项，语言类直接给出要说的话的原文。并且 input_choice 必须有 allow_free 参数允许玩家自己输入
2. ai_dialogue 事件不一定需要有 prompt，没有 prompt 的情况下角色会根据上下文自由发挥

你看得到下面列出的现场信息与最近的对话，但不要代替角色说话，也不要替玩家做决定。";

/// 单条台词进入 system 时的字符上限。
const LINE_CHAR_LIMIT: usize = 240;
/// 角色简介的字符上限。
const ROLE_INFO_LIMIT: usize = 200;
/// 「最近对话」整段的字符上限。
const RECENT_BLOCK_LIMIT: usize = 6000;
/// system 总字符上限。
const SYSTEM_CHAR_LIMIT: usize = 10000;
/// 会话历史进入请求的字符预算。
const HISTORY_CHAR_LIMIT: usize = 12000;
/// 除 system 外进入请求的最多消息条数。
const MAX_HISTORY_MESSAGES: usize = 200;
/// 最多列出多少位在场角色。
const MAX_LISTED_ROLES: usize = 12;
/// 装配好的 system：整段文本 + 分段视图 + 是否截断。
pub struct AssembledSystem {
    pub prompt: String,
    pub sections: Vec<ContextSection>,
    pub truncated: bool,
}

impl DirectorAgent {
    /// 用装配好的 system 拼出本轮请求，并把快照存进会话。
    pub async fn build_request(
        &self,
        assembled: AssembledSystem,
        source: &str,
        provider: Option<String>,
        model: Option<String>,
    ) -> (Vec<LlmMessage>, DirectorContext) {
        let mut session = self.session.lock().await;
        let (request, context) =
            compose_request(&session.messages, assembled, source, provider, model);
        session.last_context = Some(context.clone());
        (request, context)
    }

    /// 按当前现场重新装配一份快照（不覆盖上次实际请求的那份）。
    pub async fn rebuild_context(
        &self,
        assembled: AssembledSystem,
        provider: Option<String>,
        model: Option<String>,
    ) -> DirectorContext {
        let session = self.session.lock().await;
        let (_request, context) =
            compose_request(&session.messages, assembled, "rebuilt", provider, model);
        context
    }

    /// 装配导演本轮看到的 system：人设 + 当前现场 + 在场角色 + 最近对话。
    pub fn assemble(gs: &GameStatus, window: usize) -> AssembledSystem {
        let mut remaining = SYSTEM_CHAR_LIMIT;
        let mut truncated = false;
        let mut sections = Vec::new();

        push_section(
            &mut sections,
            "persona",
            "导演人设",
            DIRECTOR_PERSONA.to_string(),
            &mut remaining,
            &mut truncated,
        );
        push_section(
            &mut sections,
            "scene",
            "当前现场",
            build_scene(gs),
            &mut remaining,
            &mut truncated,
        );
        push_section(
            &mut sections,
            "roles",
            "在场角色",
            build_roles(gs),
            &mut remaining,
            &mut truncated,
        );

        let (recent, recent_truncated) =
            build_recent(gs, window, remaining.min(RECENT_BLOCK_LIMIT));
        truncated |= recent_truncated;
        push_section(
            &mut sections,
            "recent",
            "最近对话",
            recent,
            &mut remaining,
            &mut truncated,
        );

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
}

fn compose_request(
    messages: &[DirectorMessage],
    assembled: AssembledSystem,
    source: &str,
    provider: Option<String>,
    model: Option<String>,
) -> (Vec<LlmMessage>, DirectorContext) {
    let history: Vec<LlmMessage> = messages.iter().map(DirectorMessage::to_llm).collect();
    let sanitized = sanitize_tool_pairing(&history);
    let (windowed, dropped_by_count) = trim_history_by_count(&sanitized, MAX_HISTORY_MESSAGES);
    let (kept, dropped_by_chars) = trim_history(&windowed, HISTORY_CHAR_LIMIT);
    let dropped_messages = dropped_by_count + dropped_by_chars;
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

// ============================================================
// system 分段
// ============================================================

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

    let mut out = String::from("【当前现场】\n");
    out.push_str(&format!("模式：{mode}\n"));
    out.push_str(&format!("时间：{time}\n"));
    out.push_str(&format!("场景：{scene}\n"));
    out.push_str(&format!("背景：{}\n", present_value(&gs.background)));
    if let Some((track, paused, rate)) = &gs.bgm_playback {
        let status = if *paused { "已暂停" } else { "播放中" };
        out.push_str(&format!("背景音乐：{track}（{status}，{rate} 倍速）\n"));
    } else {
        out.push_str("背景音乐：无\n");
    }
    out.push_str(&format!("氛围：{}\n", present_value(&gs.background_effect)));
    let weather = crate::ai_service::tools::builtin::weather::current_weather_text(gs)
        .unwrap_or_else(|| "无".to_string());
    out.push_str(&format!("天气：{weather}\n"));
    out.push_str(&format!("当前发言者：{speaker}"));
    out
}

fn build_roles(gs: &GameStatus) -> String {
    let mut out = String::from("【在场角色】\n");
    let player = &gs.player;
    let player_name = player.user_name.trim();
    if player_name.is_empty() {
        out.push_str("玩家：未知\n");
    } else {
        let subtitle = player.user_subtitle.trim();
        if subtitle.is_empty() {
            out.push_str(&format!("玩家：{player_name}\n"));
        } else {
            out.push_str(&format!("玩家：{player_name}（{subtitle}）\n"));
        }
    }

    let mut ids: Vec<i32> = gs
        .present_role_ids
        .iter()
        .copied()
        .filter(|id| !gs.role_manager.is_player_sender(Some(*id)))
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
        out.push_str(&format!("- [{id}] {name}"));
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

/// 最近对话段，从最新往回取，装不下就停在更旧的一条之前。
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
                format!("[旁白] {content}")
            } else {
                let name = line
                    .base
                    .display_name
                    .clone()
                    .unwrap_or_else(|| gs.player.user_name.clone());
                format!("[{role_id}] {name}: {content}")
            }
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

// ============================================================
// 历史清洗与裁剪
// ============================================================

/// 丢弃不成对的工具消息：assistant 的 tool_calls 必须紧跟着全部对应的 tool 结果。
fn sanitize_tool_pairing(messages: &[LlmMessage]) -> Vec<LlmMessage> {
    let mut out = Vec::with_capacity(messages.len());
    let mut i = 0;
    while i < messages.len() {
        let message = &messages[i];
        if message.role == "tool" {
            // 前面没有承接它的 assistant，孤立结果丢弃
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
            && calls.iter().all(|call| {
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

/// 把消息切成不可拆的块：单条消息，或 assistant 的 tool_calls 加其全部 tool 结果。
fn history_blocks(messages: &[LlmMessage]) -> Vec<(usize, usize)> {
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
    blocks
}

/// 按消息条数保留最近的一段，从最旧的整块开始丢。
fn trim_history_by_count(messages: &[LlmMessage], max_messages: usize) -> (Vec<LlmMessage>, usize) {
    if messages.len() <= max_messages {
        return (messages.to_vec(), 0);
    }
    let blocks = history_blocks(messages);
    if blocks.is_empty() {
        return (Vec::new(), 0);
    }

    let mut total = 0usize;
    let mut keep_from = blocks.len();
    for (idx, (start, end)) in blocks.iter().enumerate().rev() {
        let len = end - start;
        // 最新一块无条件保留，否则窗口过小时一条都发不出去
        if total + len > max_messages && keep_from < blocks.len() {
            break;
        }
        total += len;
        keep_from = idx;
    }
    let dropped: usize = blocks
        .iter()
        .take(keep_from)
        .map(|(start, end)| end - start)
        .sum();
    (messages[blocks[keep_from].0..].to_vec(), dropped)
}

/// 历史超出预算时，从最旧的整块开始丢。
fn trim_history(messages: &[LlmMessage], budget: usize) -> (Vec<LlmMessage>, usize) {
    let blocks = history_blocks(messages);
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
        // 最新一块无条件保留，否则预算过小时一条都发不出去
        if total + len > budget && keep_from < blocks.len() {
            break;
        }
        total += len;
        keep_from = idx;
    }

    let dropped: usize = blocks
        .iter()
        .take(keep_from)
        .map(|(start, end)| end - start)
        .sum();
    (messages[blocks[keep_from].0..].to_vec(), dropped)
}
