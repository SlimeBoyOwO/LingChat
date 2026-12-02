use std::sync::Arc;

use serde_json::json;
use tokio::sync::RwLock;

use crate::ai_service::game_system::game_status::{GameStatus, GameStatusSnapshot};
use crate::ai_service::game_system::role_manager::GameRoleManager;
use crate::ai_service::game_system::status_ops::{
    TemporaryMemory, TemporaryPlacement, apply_temporary,
};
use crate::ai_service::types::{GameLine, LineBase, LlmMessage};
use crate::db::entities::line::LineAttribute;

use super::{context, model::*};

async fn game() -> GameStatus {
    GameStatus::new(GameRoleManager::new(
        std::env::temp_dir(),
        sea_orm::Database::connect("sqlite::memory:").await.unwrap(),
        Arc::new(RwLock::new(None)),
        Default::default(),
        None,
        false,
        20,
        20,
        Default::default(),
        false,
    ))
}

fn candidate() -> StoryCandidate {
    StoryCandidate {
        id: "candidate".into(),
        plan: StoryPlan {
            title: "未来剧情标题".into(),
            opening: "角色已经主动提出去阳台".into(),
            events: vec![json!({"type": "narration", "text": "未发生的后续秘密"})],
        },
        transition_turns: 3,
        narrations: vec!["窗外的雨渐渐停了".into()],
    }
}

#[tokio::test]
async fn 存档兼容旧格式且重载不会自动重演部分剧情() {
    let mut gs = game().await;
    gs.auto_story.enabled = true;
    gs.auto_story.phase = StoryPhase::Playing;
    gs.auto_story.candidate = Some(candidate());
    let token = gs.auto_story_cancel.clone();
    let stored = serde_json::to_string(&gs.to_snapshot()).unwrap();
    let snapshot: GameStatusSnapshot = serde_json::from_str(&stored).unwrap();
    gs.apply_snapshot(&snapshot);
    assert!(token.is_cancelled());
    assert!(!gs.auto_story_cancel.is_cancelled());
    assert_eq!(gs.auto_story.phase, StoryPhase::Interrupted);
    assert_eq!(
        gs.auto_story.candidate.as_ref().unwrap().plan.events.len(),
        1
    );

    let mut old = serde_json::to_value(snapshot).unwrap();
    old.as_object_mut().unwrap().remove("auto_story");
    gs.apply_snapshot(&serde_json::from_value(old).unwrap());
    assert!(!gs.auto_story.enabled);
    assert_eq!(gs.auto_story.phase, StoryPhase::Idle);
    assert!(gs.auto_story.candidate.is_none());
}

#[test]
fn 候选可跨重启保留但未完成的请求必须作废() {
    let mut state = AutoStoryState {
        enabled: true,
        phase: StoryPhase::Transition,
        candidate: Some(candidate()),
        ..Default::default()
    };
    state.recover();
    assert_eq!(state.phase, StoryPhase::Transition);
    assert_eq!(state.candidate.as_ref().unwrap().transition_turns, 3);
    state.phase = StoryPhase::Generating;
    state.candidate = None;
    state.request_id = Some("old-request".into());
    state.recover();
    assert_eq!(state.phase, StoryPhase::Idle);
    assert!(state.request_id.is_none());
    assert!(state.last_error.is_some());
}

#[test]
fn 过渡只收到开场和实际对话不会看到完整剧情() {
    let input = "我还想继续留在房间";
    let payload =
        context::transition_payload(json!({"recent_dialogue": [input]}), input, &candidate());
    let text = payload.to_string();
    assert!(text.contains(input));
    assert!(text.contains("角色已经主动提出去阳台"));
    assert!(text.contains("窗外的雨渐渐停了"));
    assert!(!text.contains("未发生的后续秘密"));
    assert!(!text.contains("未来剧情标题"));
    for action in ["wait", "enter", "abandon"] {
        let invalid: TransitionDecision = serde_json::from_value(json!({
            "action": action, "reason": "本轮判断", "narration": "不应偷偷展示的旁白",
        }))
        .unwrap();
        assert!(invalid.validate().is_err());
    }
}

#[tokio::test]
async fn 近期上下文保留整轮和长回答并排除幕后工具记录() {
    let mut gs = game().await;
    for round in 0..8 {
        for (attribute, role, content) in [
            (LineAttribute::User, Some(17), format!("玩家第{round}轮")),
            (
                LineAttribute::User,
                Some(0),
                format!("{{旁白: 实际的第{round}轮环境变化}}"),
            ),
            (
                LineAttribute::Assistant,
                Some(1),
                format!("人物第{round}轮{}尾句", "长回答".repeat(100)),
            ),
            (LineAttribute::Tool, None, "幕后工具记录".into()),
        ] {
            gs.line_list.push(GameLine::from_base(
                LineBase {
                    attribute: attribute.into(),
                    sender_role_id: role,
                    content,
                    ..Default::default()
                },
                vec![],
            ));
        }
    }
    let captured = context::capture(&gs).to_string();
    assert!(!captured.contains("玩家第0轮"));
    assert!(captured.contains("玩家第2轮"));
    assert!(captured.contains(&format!("人物第7轮{}尾句", "长回答".repeat(100))));
    assert!(!captured.contains("幕后工具记录"));
}

#[tokio::test]
async fn 临时引导只进入当前请求且取消清理不删除其他来源的提示() {
    let mut gs = game().await;
    for text in ["导演本轮方向", "插件提醒"] {
        gs.queue_temporary_memory(TemporaryMemory {
            text: text.into(),
            placement: TemporaryPlacement::IntoUser,
        });
    }
    gs.remove_temporary_memory("导演本轮方向");
    let mut messages = vec![LlmMessage::user("用户实际的话")];
    apply_temporary(&mut messages, &gs.take_temporary_memories());
    assert!(messages.last().unwrap().content.contains("插件提醒"));
    assert!(!messages.last().unwrap().content.contains("导演本轮方向"));
    assert!(gs.line_list.is_empty());
    assert!(gs.take_temporary_memories().is_empty());
}
