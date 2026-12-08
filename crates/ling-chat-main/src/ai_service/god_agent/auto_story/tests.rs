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
    let mut candidate: StoryCandidate = serde_json::from_value(json!({
        "id":"c", "plan":draft, "transition_turns":3, "narrations":[]
    }))
    .unwrap();
    assert!(runtime::finish_transition(Err(anyhow::anyhow!("超时")), &candidate).is_err());
    candidate.transition_turns = 4;
    for action in ["wait", "guide", "enter", "abandon"] {
        let decision = serde_json::from_value(json!({"action":action,"reason":"判断"})).unwrap();
        let entered = runtime::finish_transition(Ok(decision), &candidate).unwrap();
        assert_eq!(entered.action, TransitionAction::Enter);
        assert_eq!(entered.narration, "你们来到阳台。");
    }
    let fallback = runtime::finish_transition(Err(anyhow::anyhow!("超时")), &candidate).unwrap();
    assert_eq!(fallback.action, TransitionAction::Enter);
}

#[tokio::test(start_paused = true)]
async fn 修正反馈与总时限取消() {
    let task = AgentTask {
        system_prompt: String::new(),
        payload: "{}".into(),
        tool_names: vec![tools::SUBMIT_STORY.into()],
        max_rounds: 1,
    };
    for (code, expected) in [
        ("invalid_arguments", 4),
        ("unknown_tool", 4),
        ("timeout", 1),
    ] {
        let mut calls = 0;
        let result = runtime::generate_with_repairs(task.clone(), |request| {
            if calls > 0 {
                let payload: serde_json::Value = serde_json::from_str(&request.payload).unwrap();
                assert_eq!(payload["validation_error"], "缺少 content");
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

#[tokio::test]
async fn 提交定义连接业务校验并汇总素材错误() {
    let mut draft = json!({"title":"雨后","opening":"阳台","outline":"看雨","transition_guide":"走到阳台","entry_narration":"你们来到阳台。","events":[{"type":"ai_dialogue"},{"type":"background","imagePath":"missing-a.png"},{"type":"music","musicPath":"missing-b.ogg"}]});
    let schema = tools::SubmitStory.definition().function.parameters;
    validate_value("story", &schema, &draft).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let db = sea_orm::DatabaseConnection::default();
    let error = tools::validate_plan(draft.clone(), &db, directory.path())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("missing-a.png") && error.contains("missing-b.ogg"));
    draft["events"] = json!([{"type":"ai_dialogue","duration":90}]);
    let plan = tools::validate_plan(draft.clone(), &db, directory.path())
        .await
        .unwrap();
    assert_eq!(plan.events[0]["character"], "MAIN");
    draft["title"] = json!(" ");
    draft["opening"] = json!("长".repeat(1201));
    let error = validate_value("story", &schema, &draft).unwrap_err();
    assert!(error.contains("story.title") && error.contains("story.opening"));
    let value = tools::SubmitTransition
        .execute(
            &Default::default(),
            json!({"action":"wait","narration":"忽略","guidance":"忽略"}),
        )
        .await
        .unwrap();
    assert_eq!(value["decision"]["narration"], "");
    assert_eq!(value["decision"]["guidance"], "");
}

#[tokio::test(start_paused = true)]
async fn 阅读等待不设时限但通信仍可超时() {
    use crate::ai_service::god_agent::director::playback::wait_receipt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let wait = tokio::spawn(wait_receipt(rx, None));
    tokio::task::yield_now().await;
    tokio::time::advance(std::time::Duration::from_secs(3600)).await;
    assert!(!wait.is_finished());
    tx.send(Ok(())).unwrap();
    wait.await.unwrap().unwrap();
    let (_tx, rx) = tokio::sync::oneshot::channel();
    assert!(
        wait_receipt(rx, Some(std::time::Duration::from_secs(5)))
            .await
            .is_err()
    );
}
