use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use sea_orm_migration::MigratorTrait;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::ai_service::llm::{ChunkStream, ConversationTag, LlmClient, LlmConfig};
use crate::ai_service::llm::{LlmProvider, LlmResponseWithTools};
use crate::ai_service::tools::agent::{AgentTask, run_tool_agent};
use crate::ai_service::tools::executor::{
    Tool, ToolContext, ToolError, ToolResult, validate_value,
};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::{FunctionCall, LlmMessage, ToolCall, ToolDefinition};

use super::{model::*, runtime, tools};

fn draft() -> Value {
    json!({
        "title": "雨后", "opening": "角色邀请玩家看雨", "outline": "玩家决定是否去阳台",
        "transition_guide": "用人物对话和旁白引到阳台，最晚第5轮进入", "entry_narration": "你与伙伴推开门，走到雨后的阳台，在栏杆前站定。",
        "events": [
            {"type":"narration","text":"窗外雨停了"},
            {"type":"choices","options":[{"text":"去看看","actions":[{"type":"set_var","content":"visit = yes"}]}]},
            {"type":"chapter_end","end_type":"branching","options":[{"next":"balcony","condition":"visit == yes"},{"next":"end","default":true}]}
        ],
        "chapters":{"balcony":[{"type":"ai_dialogue","character":"MAIN","prompt":"结合玩家真实选择聊雨后的景色"},{"type":"chapter_end","end_type":"linear","next_chapter":"end"}]}
    })
}

// 仅替代工具的宿主依赖获取；参数定义、语义校验、数据库和素材解析均使用生产实现。
struct Submission {
    db: sea_orm::DatabaseConnection,
    data: tempfile::TempDir,
}

#[async_trait]
impl Tool for Submission {
    fn definition(&self) -> ToolDefinition {
        tools::SubmitStory.definition()
    }
    async fn execute(&self, _: &ToolContext, arguments: Value) -> Result<ToolResult, ToolError> {
        let plan = tools::validate_plan(arguments, &self.db, self.data.path()).await?;
        Ok(json!({"ok":true,"plan":plan}))
    }
}

async fn submission() -> Submission {
    let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    crate::migration::Migrator::up(&db, None).await.unwrap();
    Submission {
        db,
        data: tempfile::tempdir().unwrap(),
    }
}

struct Replies {
    drafts: Mutex<VecDeque<String>>,
    requests: Mutex<Vec<Value>>,
    delay: Duration,
}

#[async_trait]
impl LlmProvider for Arc<Replies> {
    async fn complete(
        &self,
        _: &reqwest::Client,
        _: &[LlmMessage],
        _: Option<&ConversationTag>,
    ) -> Result<String> {
        anyhow::bail!("测试只允许工具调用")
    }
    async fn complete_stream(
        &self,
        _: &reqwest::Client,
        _: &[LlmMessage],
        _: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        anyhow::bail!("后台生成不应启动流式播放")
    }
    async fn complete_with_tools(
        &self,
        _: &reqwest::Client,
        messages: &[LlmMessage],
        definitions: &[ToolDefinition],
        _: Option<&str>,
        _: Option<&ConversationTag>,
    ) -> Result<LlmResponseWithTools> {
        assert_eq!(definitions.len(), 1);
        assert_eq!(definitions[0].function.name, tools::SUBMIT_STORY);
        assert_eq!(
            definitions[0].function.parameters,
            tools::SubmitStory.definition().function.parameters
        );
        self.requests
            .lock()
            .unwrap()
            .push(serde_json::from_str(&messages[1].content).unwrap());
        tokio::time::sleep(self.delay).await;
        let arguments = self
            .drafts
            .lock()
            .unwrap()
            .pop_front()
            .expect("不应多调用模型");
        Ok(LlmResponseWithTools {
            content: None,
            tool_calls: Some(vec![ToolCall {
                id: "test-call".into(),
                type_: "function".into(),
                function: FunctionCall {
                    name: tools::SUBMIT_STORY.into(),
                    arguments,
                },
            }]),
            usage: None,
        })
    }
}

fn task() -> AgentTask {
    AgentTask {
        system_prompt: "编写小剧情".into(),
        payload: json!({"actual_context":{"recent_dialogue":["原始对话"]}}).to_string(),
        tool_names: vec![tools::SUBMIT_STORY.into()],
        max_rounds: 1,
    }
}

fn client(drafts: Vec<String>, delay: Duration) -> (Arc<LlmClient>, Arc<Replies>) {
    let replies = Arc::new(Replies {
        drafts: Mutex::new(drafts.into()),
        requests: Mutex::new(Vec::new()),
        delay,
    });
    let config = LlmConfig {
        provider: "test".into(),
        model: "test".into(),
        api_key: String::new(),
        base_url: String::new(),
        timeout_secs: 300,
        temperature: None,
        top_p: None,
        enable_thinking: false,
        reasoning_effort: None,
        fast_mode: false,
        support_vision: false,
    };
    let llm = Arc::new(LlmClient::new(
        config,
        reqwest::Client::new(),
        Box::new(replies.clone()),
    ));
    (llm, replies)
}

async fn game(host: &Submission) -> crate::ai_service::game_system::game_status::GameStatus {
    use crate::ai_service::game_system::{game_status::GameStatus, role_manager::GameRoleManager};
    GameStatus::new(GameRoleManager::new(
        host.data.path().into(),
        host.db.clone(),
        Arc::new(tokio::sync::RwLock::new(None)),
        Default::default(),
        None,
        false,
        250,
        30,
        Default::default(),
        false,
    ))
}

#[tokio::test]
async fn 真实校验结果写入候选但过期取消和失败不会进入播放或事实历史() {
    let host = submission().await;
    let plan = tools::validate_plan(draft(), &host.db, host.data.path())
        .await
        .unwrap();
    for invalidation in [
        "generation",
        "request",
        "disabled",
        "cancel",
        "phase",
        "valid",
        "failure",
    ] {
        let mut gs = game(&host).await;
        gs.auto_story.enabled = true;
        gs.auto_story.phase = StoryPhase::Generating;
        gs.auto_story.request_id = Some("request".into());
        let generation = gs.preview_generation;
        let cancel = CancellationToken::new();
        match invalidation {
            "generation" => gs.preview_generation += 1,
            "request" => gs.auto_story.request_id = Some("new-request".into()),
            "disabled" => gs.auto_story.enabled = false,
            "cancel" => cancel.cancel(),
            "phase" => gs.auto_story.phase = StoryPhase::Idle,
            _ => {},
        }
        let result = if invalidation == "failure" {
            Err(anyhow::anyhow!("连续 3 次修正后仍未通过校验"))
        } else {
            Ok(plan.clone())
        };
        let applied = runtime::apply_generation_result(
            &mut gs,
            generation,
            "request".into(),
            &cancel,
            result,
        );
        assert_eq!(applied, matches!(invalidation, "valid" | "failure"));
        assert_eq!(gs.auto_story.candidate.is_some(), invalidation == "valid");
        assert!(gs.script_status.is_none());
        assert!(gs.line_list.is_empty());
        if invalidation == "failure" {
            assert_eq!(gs.auto_story.phase, StoryPhase::Idle);
            assert!(gs.auto_story.request_id.is_none());
            assert!(
                gs.auto_story
                    .last_error
                    .as_ref()
                    .unwrap()
                    .contains("连续 3 次修正")
            );
        }
        if invalidation == "valid" {
            assert_eq!(gs.auto_story.phase, StoryPhase::Ready);
            assert!(!runtime::apply_generation_result(
                &mut gs,
                generation,
                "request".into(),
                &cancel,
                Ok(plan.clone())
            ));
            assert_eq!(gs.auto_story.candidate.as_ref().unwrap().id, "request");
        }
    }
}

#[cfg(target_os = "windows")]
#[path = "playback_tests.rs"]
mod playback_tests;

#[test]
fn 事件字典通过工具参数约束嵌套动作并汇总错误() {
    let definition = tools::SubmitStory.definition();
    let schema = &definition.function.parameters;
    let variants = schema
        .pointer("/properties/events/items/anyOf")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(variants.len(), tools::STORY_EVENTS.len());
    for spec in crate::ai_service::game_system::script_engine::schema::build_schema().events {
        let branch = variants
            .iter()
            .find(|v| v["properties"]["type"]["enum"][0] == spec.type_key)
            .unwrap();
        let common = crate::ai_service::god_agent::director::event_tools::parameters_of(&spec);
        for field in spec.fields {
            assert_eq!(
                branch["properties"][field.key]["type"],
                common["properties"][field.key]["type"]
            );
        }
    }
    let mut value = draft();
    assert!(validate_value("story", schema, &value).is_ok());
    value["events"][1]["options"][0]["actions"][0] =
        json!({"type":"set_var","expression":"visit = yes"});
    value["chapters"]["balcony"][0]["prompt"] = json!(42);
    let error = validate_value("story", schema, &value).unwrap_err();
    assert!(
        error.contains("events[1].options[0].actions[0] 缺少必填字段 content"),
        "{error}"
    );
    assert!(error.contains("未知字段 expression"), "{error}");
    assert!(
        error.contains("chapters.balcony[0].prompt 必须是 string"),
        "{error}"
    );
    value = draft();
    value["events"][2]["end_type"] = json!("wrong");
    assert!(
        validate_value("story", schema, &value)
            .unwrap_err()
            .contains("events[2].end_type 必须为以下值之一")
    );
    let mut common =
        crate::ai_service::god_agent::director::event_tools::EventTool::new("background")
            .definition();
    assert!(
        validate_value(
            "background",
            &common.function.parameters,
            &json!({"imagePath":"none"})
        )
        .is_ok()
    );
    common = crate::ai_service::god_agent::director::event_tools::EventTool::new("narration")
        .definition();
    assert!(
        validate_value(
            "narration",
            &common.function.parameters,
            &json!({"text":"正常旁白"})
        )
        .is_ok()
    );
}

#[tokio::test]
async fn 工具反馈驱动至多三次修正且成功立即停止() {
    for failures in [0, 1, 3, 4] {
        let host = submission().await;
        let registry = ToolRegistry::new();
        registry.register(Arc::new(host)).unwrap();
        let mut invalid = draft();
        invalid["events"][1]["options"][0]["actions"][0] =
            json!({"type":"set_var","expression":"visit = yes"});
        let mut semantic = draft();
        semantic["events"][0]["condition"] = json!("visit > 3");
        let mut drafts: Vec<_> = (0..failures)
            .map(|index| match index {
                0 => "{invalid-json".into(),
                2 => semantic.to_string(),
                _ => invalid.to_string(),
            })
            .collect();
        if failures < 4 {
            drafts.push(draft().to_string());
        }
        let (llm, replies) = client(drafts.clone(), Duration::ZERO);
        let result = runtime::generate_with_repairs(task(), |request| {
            let llm = llm.clone();
            let registry = &registry;
            async move { run_tool_agent(&llm, registry, &request, None).await }
        })
        .await;
        assert_eq!(result.is_ok(), failures < 4);
        if let Err(error) = &result {
            assert!(format!("{error:#}").contains("连续 3 次修正"));
        }
        let requests = replies.requests.lock().unwrap();
        assert_eq!(requests.len(), (failures + 1).min(4));
        for (index, request) in requests.iter().enumerate().skip(1) {
            assert_eq!(request["original_request"], requests[0]);
            assert_eq!(request["previous_submission"][0], drafts[index - 1]);
            assert!(
                request["original_request"]
                    .get("original_request")
                    .is_none()
            );
            let error = request["validation_error"].as_str().unwrap();
            assert!(
                error.contains(match index {
                    1 => "JSON",
                    3 => "不支持的条件",
                    _ => "content",
                }),
                "{error}"
            );
            assert!(
                request["tool_results"][0]
                    .as_str()
                    .unwrap()
                    .contains("invalid_")
            );
        }
    }
}

#[tokio::test]
async fn 模型请求故障与工具执行故障不会被当作草稿继续修正() {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let error = runtime::generate_with_repairs(task(), |_| {
        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        async { anyhow::bail!("连接失败") }
    })
    .await
    .unwrap_err();
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(format!("{error:#}").contains("生成模型请求失败"));
    let registry = ToolRegistry::new();
    registry.register(Arc::new(tools::SubmitStory)).unwrap();
    let (llm, replies) = client(vec![draft().to_string()], Duration::ZERO);
    let error = runtime::generate_with_repairs(task(), |request| {
        let llm = llm.clone();
        let registry = &registry;
        async move { run_tool_agent(&llm, registry, &request, None).await }
    })
    .await
    .unwrap_err();
    assert!(format!("{error:#}").contains("剧本提交工具执行失败"));
    assert_eq!(replies.requests.lock().unwrap().len(), 1);
    let missing = ToolRegistry::new();
    let context = ToolContext::new([tools::SUBMIT_STORY.to_string()].into());
    let result = crate::ai_service::tools::executor::ToolExecutor::new(&missing)
        .execute(tools::SUBMIT_STORY, "{}", &context)
        .await;
    assert!(result.contains("unknown_tool"));
    let mut attempts = 0;
    let error = runtime::generate_with_repairs(task(), |_| {
        attempts += 1;
        let result = result.clone();
        async move {
            Ok(crate::ai_service::tools::agent::AgentOutput {
                text: String::new(),
                calls: vec![crate::ai_service::tools::agent::AgentCall {
                    name: tools::SUBMIT_STORY.into(),
                    arguments: "{}".into(),
                    result,
                    ok: false,
                }],
            })
        }
    })
    .await
    .unwrap_err();
    assert_eq!(attempts, 1);
    assert!(format!("{error:#}").contains("剧本提交工具执行失败"));
}

#[tokio::test]
async fn 提交校验使用真实角色库和素材目录并统计全部章节() {
    use crate::db::entities::role;
    use sea_orm::{ActiveModelTrait, Set};
    let host = submission().await;
    let role = role::ActiveModel {
        name: Set("测试人物".into()),
        role_type: Set(role::RoleType::Main),
        identity_relations_seeded: Set(0),
        ..Default::default()
    }
    .insert(&host.db)
    .await
    .unwrap();
    let mut value = draft();
    value["roles"] = json!({"GUEST":role.id});
    value["chapters"]["balcony"][0]["character"] = json!("GUEST");
    assert!(
        host.execute(&ToolContext::default(), value.clone())
            .await
            .is_ok()
    );
    value["roles"]["GUEST"] = json!(99999);
    assert!(
        host.execute(&ToolContext::default(), value)
            .await
            .unwrap_err()
            .to_string()
            .contains("不存在")
    );
    for count in [32, 50, 51] {
        let mut value = draft();
        value["events"] = json!(vec![json!({"type":"narration","text":"雨声"}); count - 2]);
        let result = host.execute(&ToolContext::default(), value).await;
        assert_eq!(
            result.is_ok(),
            count <= MAX_STORY_EVENTS,
            "{count}: {result:?}"
        );
    }
    let mut value = draft();
    value["events"][0] = json!({"type":"background","imagePath":"rain.webp"});
    assert!(
        host.execute(&ToolContext::default(), value.clone())
            .await
            .unwrap_err()
            .to_string()
            .contains("找不到素材")
    );
    let assets = host.data.path().join("game_data/backgrounds");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("rain.webp"), b"fixture").unwrap();
    assert!(
        host.execute(&ToolContext::default(), value.clone())
            .await
            .is_ok()
    );
    value["events"][2]["options"][0]["next"] = json!("missing");
    assert!(
        host.execute(&ToolContext::default(), value)
            .await
            .unwrap_err()
            .to_string()
            .contains("章节目标 missing")
    );
}

#[tokio::test]
async fn 五分钟总预算覆盖修正且取消后不再调用() {
    for cancel_at in [None, Some(160)] {
        let host = submission().await;
        let mut gs = game(&host).await;
        gs.auto_story.enabled = true;
        gs.auto_story.phase = StoryPhase::Generating;
        gs.auto_story.request_id = Some("deadline".into());
        let registry = ToolRegistry::new();
        registry.register(Arc::new(host)).unwrap();
        tokio::time::pause();
        let (llm, replies) = client(vec!["{invalid-json".into(); 4], Duration::from_secs(110));
        let cancel = CancellationToken::new();
        if let Some(seconds) = cancel_at {
            let token = cancel.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                token.cancel();
            });
        }
        let started = tokio::time::Instant::now();
        let result = runtime::generation_budget(
            &cancel,
            runtime::generate_with_repairs(task(), |request| {
                let llm = llm.clone();
                let registry = &registry;
                async move { run_tool_agent(&llm, registry, &request, None).await }
            }),
        )
        .await;
        let expected = Duration::from_secs(cancel_at.unwrap_or(300));
        assert!(
            started.elapsed() >= expected
                && started.elapsed() <= expected + Duration::from_millis(2)
        );
        assert_eq!(
            replies.requests.lock().unwrap().len(),
            if cancel_at.is_some() { 2 } else { 3 }
        );
        if cancel_at.is_some() {
            assert!(result.is_none());
        } else {
            let result = result.unwrap();
            assert!(result.as_ref().unwrap_err().to_string().contains("五分钟"));
            let generation = gs.preview_generation;
            assert!(runtime::apply_generation_result(
                &mut gs,
                generation,
                "deadline".into(),
                &cancel,
                result
            ));
            assert_eq!(gs.auto_story.phase, StoryPhase::Idle);
            assert!(gs.auto_story.candidate.is_none() && gs.line_list.is_empty());
            assert!(!runtime::apply_generation_result(
                &mut gs,
                generation,
                "deadline".into(),
                &cancel,
                Ok(serde_json::from_value(draft()).unwrap())
            ));
        }
        tokio::time::resume();
    }
}
