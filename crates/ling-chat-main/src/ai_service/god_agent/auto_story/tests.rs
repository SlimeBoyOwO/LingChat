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

#[test]
fn 自动剧情事件集合与现有引擎字典一致() {
    let schema = crate::ai_service::game_system::script_engine::schema::build_schema();
    let engine: std::collections::BTreeSet<_> =
        schema.events.iter().map(|event| event.type_key).collect();
    let supported: std::collections::BTreeSet<_> =
        super::tools::STORY_EVENTS.iter().copied().collect();
    assert_eq!(supported, engine);
}

#[test]
fn 草稿缺少事件类型时在提交入口拒绝且旧存档兼容大纲字段() {
    use crate::ai_service::tools::executor::{Tool, validate_value};
    let definition = super::tools::SubmitStory.definition();
    let mut value = json!({
        "title": "阳台", "opening": "聊天结束后", "outline": "看雨并选择聊天话题",
        "transition_guide": "用对话和旁白引到阳台", "entry_narration": "你们推开门，走到雨后的阳台。",
        "events": [{"text": "雨停了"}]
    });
    assert!(
        validate_value("story", &definition.function.parameters, &value)
            .unwrap_err()
            .contains("events[0] 缺少必填字段 type")
    );
    value["events"][0]["type"] = json!("narration");
    assert!(validate_value("story", &definition.function.parameters, &value).is_ok());
    value["chapters"] = json!({"balcony": [{"text": "雨停了"}]});
    assert!(
        validate_value("story", &definition.function.parameters, &value)
            .unwrap_err()
            .contains("chapters.balcony[0] 缺少必填字段 type")
    );
    for invalid in [json!(""), json!("unknown"), json!(null), json!(42)] {
        value["chapters"]["balcony"][0]["type"] = invalid;
        assert!(
            validate_value("story", &definition.function.parameters, &value)
                .unwrap_err()
                .contains("chapters.balcony[0].type")
        );
    }
    value.as_object_mut().unwrap().remove("chapters");
    value.as_object_mut().unwrap().remove("outline");
    let plan: StoryPlan = serde_json::from_value(value).unwrap();
    assert!(plan.outline.is_empty());
    let state: AutoStoryState = serde_json::from_value(json!({})).unwrap();
    assert!(state.notice.is_none());
}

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

#[test]
fn 计数达到阈值立即清零且候选结束前不累计() {
    for interval in [1, 8] {
        let mut state = AutoStoryState {
            enabled: true,
            interval,
            ..Default::default()
        };
        for round in 1..interval {
            assert!(!state.complete_round());
            assert_eq!(state.completed_rounds, round);
        }
        assert!(state.complete_round());
        assert_eq!(state.phase, StoryPhase::Generating);
        for phase in [
            StoryPhase::Generating,
            StoryPhase::Ready,
            StoryPhase::Transition,
            StoryPhase::Entering,
            StoryPhase::Playing,
            StoryPhase::Interrupted,
        ] {
            state.phase = phase;
            assert!(!state.complete_round());
            assert_eq!(state.completed_rounds, 0);
        }
        state.abandon();
        assert_eq!(state.complete_round(), interval == 1);
        assert_eq!(state.completed_rounds, if interval == 1 { 0 } else { 1 });
        state.abandon();
        state.enabled = false;
        assert!(!state.complete_round());
        assert_eq!(state.completed_rounds, 0);
    }
}

#[tokio::test]
async fn 旁白投递失败撤回历史且不删除已发生的内容() {
    let mut gs = game().await;
    let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    super::runtime::record_narration(&mut gs, &db, "原本的环境", || Ok(()))
        .await
        .unwrap();
    let original = gs.line_list[0].content().to_string();
    let result = super::runtime::record_narration(&mut gs, &db, "没有投递的旁白", || {
        Err(anyhow::anyhow!("窗口失效"))
    })
    .await;
    assert!(result.is_err());
    assert_eq!(gs.line_list.len(), 1);
    assert_eq!(gs.line_list[0].content(), original);
}

fn candidate() -> StoryCandidate {
    StoryCandidate {
        id: "candidate".into(),
        plan: StoryPlan {
            title: "未来剧情标题".into(),
            opening: "角色已经主动提出去阳台".into(),
            outline: "阳台上的一次交谈，玩家可以选择话题".into(),
            transition_guide: "用人物对话和公开旁白引到阳台，不重复确认".into(),
            entry_narration: "你们一起推开玻璃门，来到雨后的阳台，在栏杆边站定。".into(),
            events: vec![json!({"type": "narration", "text": "未发生的后续秘密"})],
            chapters: Default::default(),
            roles: Default::default(),
        },
        transition_turns: 3,
        transition_start: None,
        narrations: vec!["窗外的雨渐渐停了".into()],
    }
}

#[test]
fn 小剧情章节跳转不能越过候选边界() {
    let mut plan = candidate().plan;
    plan.events.push(
        json!({"type": "chapter_end", "end_type": "branching", "options": [{"next": "balcony"}]}),
    );
    assert!(plan.validate_chapters().is_err());
    plan.chapters.insert(
        "balcony".into(),
        vec![json!({"type": "chapter_end", "end_type": "linear", "next_chapter": "end"})],
    );
    assert!(plan.validate_chapters().is_ok());
    assert_eq!(plan.chapter("intro").unwrap().len(), 2);
    assert!(plan.chapter("outside").is_none());
    plan.chapters.insert(
        "end".into(),
        vec![json!({"type": "narration", "text": "错误章节"})],
    );
    assert!(plan.validate_chapters().is_err());
}

#[test]
fn 旧候选无需迁移且分支事件计入总规模() {
    let mut plan: StoryPlan = serde_json::from_value(json!({
        "title": "旧草案", "opening": "在室内", "events": [{"type": "narration", "text": "下雨了"}]
    }))
    .unwrap();
    assert!(plan.validate_chapters().is_ok());
    plan.chapters.insert(
        "later".into(),
        vec![json!({"type": "narration", "text": "雨声"}); MAX_STORY_EVENTS],
    );
    assert!(plan.validate_chapters().is_err());
}

#[test]
fn 分支草案拒绝缺失目标和无名的模型选项() {
    let mut plan = candidate().plan;
    plan.events =
        vec![json!({"type": "chapter_end", "end_type": "ai_judged", "options": [{"next": "end"}]})];
    assert!(plan.validate_chapters().is_err());
    plan.events[0]["options"][0]["name"] = json!("结束这段剧情");
    assert!(plan.validate_chapters().is_ok());
    plan.events[0]["options"] = json!([{ "name": "没有目标" }]);
    assert!(plan.validate_chapters().is_err());
}

#[test]
fn 选项赋值能驱动现有条件且拒绝静默无效动作() {
    use super::tools::validate_actions;
    use crate::ai_service::game_system::script_engine::events::evaluate_condition;
    use crate::ai_service::game_system::script_engine::utils::script_function::{
        apply_variable_action, parse_variable_action,
    };
    let mut event = json!({"type": "choices", "options": [
        {"text": "去阳台", "actions": [{"type": "set_var", "content": "visit = true"}]},
        {"text": "留在这里", "actions": [{"type": "set_var", "content": "visit = false"}]}
    ]});
    assert!(validate_actions(&event).is_ok());
    let (op, name, value) = parse_variable_action(
        event["options"][0]["actions"][0]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let mut vars = serde_json::Map::new();
    vars.insert(name, apply_variable_action(op, None, value));
    assert!(evaluate_condition("visit == true", &vars));
    assert!(!evaluate_condition("visit == false", &vars));
    event["options"][0]["actions"][0]["content"] = json!("不合法赋值");
    assert!(validate_actions(&event).is_err());
    assert!(validate_actions(&json!({"type": "set_variable", "options": [{"actions": [{"type": "add_line", "content": "伪造台词"}]}]})).is_err());
    assert!(
        validate_actions(
            &json!({"type": "choices", "options": [{"text": "同名"}, {"text": "同名"}]})
        )
        .is_err()
    );
    assert!(validate_actions(&json!({"type": "choices", "allow_free": true, "options": [{"actions": [{"type": "set_var", "content": "custom = true"}]}]})).is_ok());
}

#[test]
fn 不支持的条件与非整数轮数必须在播放前拒绝() {
    use super::tools::validate_conditions;
    for condition in [
        "flag",
        "flag == true",
        "count != -1",
        "topic == 'a > b'",
        "话题 == 下雨",
    ] {
        assert!(
            validate_conditions(&json!({"condition": condition})).is_ok(),
            "{condition}"
        );
    }
    for condition in [
        "count > 1",
        "flag && other",
        "!flag",
        "(flag)",
        "flag == true && other",
        "topic == a + b",
    ] {
        for event in [
            json!({"condition": condition}),
            json!({"options": [{"condition": condition}]}),
        ] {
            assert!(validate_conditions(&event).is_err(), "{condition}");
        }
    }
    for rounds in [json!(1.5), json!(2147483648_i64), json!("2")] {
        assert!(validate_conditions(&json!({"max_rounds": rounds})).is_err());
    }
    assert!(validate_conditions(&json!({"max_rounds": 1})).is_ok());
}

#[tokio::test]
async fn 存档兼容旧格式且重载不会自动重演部分剧情() {
    let mut gs = game().await;
    gs.auto_story.enabled = true;
    gs.auto_story.phase = StoryPhase::Playing;
    gs.auto_story.candidate = Some(candidate());
    gs.current_role_id = Some(22);
    gs.auto_story.previous_role_id = Some(17);
    gs.auto_story.progress = Some(StoryProgress {
        chapter: "balcony".into(),
        completed_events: 2,
        vars: serde_json::from_value(json!({"visit": true})).unwrap(),
    });
    let token = gs.auto_story_cancel.clone();
    let stored = serde_json::to_string(&gs.to_snapshot()).unwrap();
    let snapshot: GameStatusSnapshot = serde_json::from_str(&stored).unwrap();
    gs.apply_snapshot(&snapshot);
    assert!(token.is_cancelled());
    assert!(!gs.auto_story_cancel.is_cancelled());
    assert_eq!(gs.auto_story.phase, StoryPhase::Interrupted);
    assert_eq!(gs.current_role_id, Some(17));
    assert_eq!(
        gs.auto_story.progress.as_ref().unwrap().vars["visit"],
        json!(true)
    );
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
fn 过渡收到引导方向和剩余轮次但不会看到完整剧情() {
    let input = "我还想继续留在房间";
    let payload =
        context::transition_payload(json!({"recent_dialogue": [input]}), input, &candidate());
    let text = payload.to_string();
    assert!(text.contains(input));
    assert!(text.contains("角色已经主动提出去阳台"));
    assert!(text.contains("窗外的雨渐渐停了"));
    assert!(text.contains("不重复确认"));
    assert_eq!(payload["current_turn"], 4);
    assert_eq!(payload["remaining_turns"], 1);
    assert_eq!(payload["max_turns"], 5);
    assert!(!text.contains("未发生的后续秘密"));
    assert!(!text.contains("未来剧情标题"));
    for action in ["wait", "abandon"] {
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
    let from_start = context::capture_since(&gs, 0).to_string();
    assert!(from_start.contains("玩家第0轮"));
    assert!(from_start.contains("玩家第7轮"));
    assert!(!from_start.contains("幕后工具记录"));
}

#[tokio::test]
async fn 进入工具接受公开旁白且第五轮不会继续等待或因错误错过入场() {
    use crate::ai_service::tools::executor::{Tool, ToolContext, validate_value};
    let tool = super::tools::SubmitTransition;
    let arguments = json!({
        "action": "enter", "reason": "旁白补齐开场", "narration": "雨后的空气".repeat(150),
        "guidance": "简短承接后开始剧情"
    });
    validate_value(
        "transition",
        &tool.definition().function.parameters,
        &arguments,
    )
    .unwrap();
    let output = tool
        .execute(&ToolContext::new(Default::default()), arguments)
        .await
        .unwrap();
    let entered: TransitionDecision = serde_json::from_value(output["decision"].clone()).unwrap();
    assert_eq!(entered.action, TransitionAction::Enter);
    assert!(entered.narration.chars().count() > 500);

    let mut candidate = candidate();
    let wait = TransitionDecision {
        action: TransitionAction::Wait,
        reason: "尚未出发".into(),
        narration: String::new(),
        guidance: String::new(),
    };
    assert_eq!(
        super::runtime::finish_transition(Ok(wait.clone()), &candidate)
            .unwrap()
            .action,
        TransitionAction::Wait
    );
    assert_eq!(
        super::runtime::finish_transition(Ok(entered.clone()), &candidate)
            .unwrap()
            .action,
        TransitionAction::Enter
    );
    assert!(super::runtime::finish_transition(Err(anyhow::anyhow!("超时")), &candidate).is_err());
    candidate.transition_turns = 4;
    for result in [
        Ok(wait),
        Err(anyhow::anyhow!("参数错误")),
        Err(anyhow::anyhow!("超时")),
    ] {
        let decision = super::runtime::finish_transition(result, &candidate).unwrap();
        assert_eq!(decision.action, TransitionAction::Enter);
        assert_eq!(decision.narration, candidate.plan.entry_narration);
        assert!(decision.guidance.contains("不要再询问"));
    }
    let narration = entered.narration.clone();
    assert_eq!(
        super::runtime::finish_transition(Ok(entered), &candidate)
            .unwrap()
            .narration,
        narration
    );
    candidate.plan.entry_narration.clear();
    candidate.transition_turns = 13;
    assert!(
        !super::runtime::finish_transition(Err(anyhow::anyhow!("旧候选")), &candidate)
            .unwrap()
            .narration
            .is_empty()
    );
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
