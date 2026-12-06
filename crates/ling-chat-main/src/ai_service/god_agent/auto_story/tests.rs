use super::{model::*, runtime, tools};
use crate::ai_service::tools::{
    agent::{AgentCall, AgentOutput, AgentTask},
    executor::{Tool, validate_value},
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[test]
fn 草稿参数校验与第五轮入场衔接() {
    let mut draft = json!({
        "title":"雨后", "opening":"阳台", "outline":"看雨", "transition_guide":"走到阳台", "entry_narration":"你们来到阳台。",
        "events":[{"type":"choices","options":[{"text":"看雨","actions":[{"type":"set_var"}]}]}]
    });
    let schema = tools::SubmitStory.definition().function.parameters;
    let error = validate_value("story", &schema, &draft).unwrap_err();
    assert!(error.contains("options[0].actions[0] 缺少必填字段 content"));
    draft["events"][0]["options"][0]["actions"][0]["content"] = json!("visit = yes");
    validate_value("story", &schema, &draft).unwrap();
    let mut plan: StoryPlan = serde_json::from_value(draft).unwrap();
    plan.events = vec![json!({"type":"narration","text":"雨停了"}); 50];
    plan.validate_chapters().unwrap();
    plan.events.push(json!({"type":"narration","text":"继续"}));
    assert!(plan.validate_chapters().is_err());
    let mut candidate: StoryCandidate = serde_json::from_value(json!({
        "id":"c", "plan":plan, "transition_turns":3, "narrations":[]
    }))
    .unwrap();
    assert!(candidate.transition_start.is_none());
    assert!(runtime::finish_transition(Err(anyhow::anyhow!("超时")), &candidate).is_err());
    candidate.transition_turns = 4;
    for action in ["wait", "guide", "enter", "abandon"] {
        let decision = serde_json::from_value(json!({"action":action,"reason":"判断"})).unwrap();
        let entered = runtime::finish_transition(Ok(decision), &candidate).unwrap();
        assert_eq!(entered.action, TransitionAction::Enter);
        assert_eq!(entered.narration, "你们来到阳台。");
    }
    assert_eq!(
        runtime::finish_transition(Err(anyhow::anyhow!("超时")), &candidate)
            .unwrap()
            .action,
        TransitionAction::Enter
    );
    let mut state: AutoStoryState =
        serde_json::from_value(json!({"enabled":true,"interval":1})).unwrap();
    assert!(state.complete_round());
    assert!(!state.complete_round());
    state.phase = StoryPhase::Playing;
    state.recover();
    assert_eq!(state.phase, StoryPhase::Interrupted);
}

#[tokio::test(start_paused = true)]
async fn 修正反馈与总时限取消() {
    let task = AgentTask {
        system_prompt: String::new(),
        payload: "{}".into(),
        tool_names: vec![tools::SUBMIT_STORY.into()],
        max_rounds: 1,
    };
    for (code, expected) in [("invalid_arguments", 4), ("timeout", 1)] {
        let mut calls = 0;
        let result = runtime::generate_with_repairs(task.clone(), |request| {
            if calls > 0 {
                let payload: serde_json::Value = serde_json::from_str(&request.payload).unwrap();
                assert!(
                    payload["validation_error"]
                        .as_str()
                        .unwrap()
                        .contains("content")
                );
                assert_eq!(payload["previous_submission"][0], "{}");
            }
            calls += 1;
            std::future::ready(Ok(AgentOutput {
                text: String::new(),
                calls: vec![AgentCall {
                    name: tools::SUBMIT_STORY.into(),
                    arguments: "{}".into(),
                    ok: false,
                    result: json!({"ok":false,"error":{"code":code,"message":"缺少 content"}})
                        .to_string(),
                }],
            }))
        })
        .await;
        assert!(result.is_err());
        assert_eq!(calls, expected);
    }
    let cancel = CancellationToken::new();
    let timeout = runtime::generation_budget(&cancel, std::future::pending())
        .await
        .unwrap();
    assert!(timeout.unwrap_err().to_string().contains("五分钟"));
    cancel.cancel();
    assert!(
        runtime::generation_budget(&cancel, std::future::pending())
            .await
            .is_none()
    );
}
