use super::*;
use crate::ai_service::game_system::{
    auto_save::AutoSaveManager,
    script_engine::{events::ScriptContext, events_handler::EventsHandler},
};
use crate::ai_service::message_system::{game_clock::GameClock, processor::MessageProcessor};
use crate::ai_service::tools::{settings::SharedToolSettings, tool_rag::ToolRag};
use crate::ai_service::{embedding_remote, service::AIService, types::CharacterSettings};
use crate::db::{
    entities::{line, role},
    managers::save_repo::SaveRepo,
};
use sea_orm::{ActiveModelTrait, EntityTrait, Set};
use tauri::{Listener, Manager};

struct NoPlugins;
#[async_trait]
impl crate::plugin_contract::PluginResourceSource for NoPlugins {
    async fn visible_file_entries(
        &self,
        _: crate::plugin_contract::ResourceKind,
    ) -> Vec<crate::plugin_contract::PluginResourceEntry> {
        Vec::new()
    }
    async fn plugin_skill_dir(&self, _: &str, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

struct Dialogue(Arc<Mutex<Vec<Vec<LlmMessage>>>>);
#[async_trait]
impl LlmProvider for Dialogue {
    async fn complete(
        &self,
        _: &reqwest::Client,
        _: &[LlmMessage],
        _: Option<&ConversationTag>,
    ) -> Result<String> {
        anyhow::bail!("只允许播放时流式对话")
    }
    async fn complete_stream(
        &self,
        _: &reqwest::Client,
        messages: &[LlmMessage],
        _: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        use crate::ai_service::llm::LlmChunk;
        self.0.lock().unwrap().push(messages.to_vec());
        Ok(Box::pin(futures_util::stream::iter(vec![
            Ok(LlmChunk::Reasoning("根据真实选择看雨".into())),
            Ok(LlmChunk::Content(
                "【高兴】我们一起看看雨后的天空吧。".into(),
            )),
        ])))
    }
}

struct TransitionReplies(Arc<Mutex<Vec<Value>>>);

#[async_trait]
impl LlmProvider for TransitionReplies {
    async fn complete(
        &self,
        _: &reqwest::Client,
        _: &[LlmMessage],
        _: Option<&ConversationTag>,
    ) -> Result<String> {
        anyhow::bail!("衔接只使用工具调用")
    }
    async fn complete_stream(
        &self,
        _: &reqwest::Client,
        _: &[LlmMessage],
        _: Option<&ConversationTag>,
    ) -> Result<ChunkStream> {
        anyhow::bail!("衔接不生成流式台词")
    }
    async fn complete_with_tools(
        &self,
        _: &reqwest::Client,
        messages: &[LlmMessage],
        definitions: &[ToolDefinition],
        _: Option<&str>,
        _: Option<&ConversationTag>,
    ) -> Result<LlmResponseWithTools> {
        assert_eq!(definitions[0].function.name, tools::SUBMIT_TRANSITION);
        let payload: Value = serde_json::from_str(&messages.last().unwrap().content)?;
        let round = payload["current_turn"].as_u64().unwrap();
        self.0.lock().unwrap().push(payload);
        let arguments = if round < 5 {
            json!({"action":"guide","reason":"向阳台推进","narration":format!("第{round}轮，门外的雨声渐渐停下。"),"guidance":"向阳台推进"})
        } else {
            json!({"action":"wait","reason":"还想等待","narration":"错误的组合，不应展示"})
        };
        Ok(LlmResponseWithTools {
            content: None,
            usage: None,
            tool_calls: Some(vec![ToolCall {
                id: format!("transition-{round}"),
                type_: "function".into(),
                function: FunctionCall {
                    name: tools::SUBMIT_TRANSITION.into(),
                    arguments: arguments.to_string(),
                },
            }]),
        })
    }
}

// 无窗口宿主；外部模型、插件和 ONNX 服务停用，其余播放及记录模块使用生产实现。
#[tokio::test]
async fn 合法候选接入事件引擎并把实际对话选择和思考写入存档() {
    let host = submission().await;
    crate::data_dir::init_test_data_dir(host.data.path().to_path_buf());
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().app.app_directories_override = Some(
        tauri::utils::config::AppDirectoriesOverride::Root(host.data.path().join("app")),
    );
    let app = tauri::Builder::<tauri::Wry>::default()
        .any_thread()
        .plugin(tauri_plugin_store::Builder::default().build())
        .build(context)
        .unwrap();
    assert!(app.webview_windows().is_empty());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (config_client, _) = client(Vec::new(), Duration::ZERO);
    let llm = Arc::new(LlmClient::new(
        config_client.config().clone(),
        reqwest::Client::new(),
        Box::new(Dialogue(requests.clone())),
    ));
    let slot = Arc::new(tokio::sync::RwLock::new(Some(llm.clone())));
    let transition_requests = Arc::new(Mutex::new(Vec::new()));
    let transition_llm = Arc::new(LlmClient::new(
        config_client.config().clone(),
        reqwest::Client::new(),
        Box::new(TransitionReplies(transition_requests.clone())),
    ));
    let service = Arc::new(tokio::sync::Mutex::new(
        AIService::new(
            host.db.clone(),
            host.data.path().into(),
            slot.clone(),
            Default::default(),
            None,
            false,
            250,
            30,
            Default::default(),
            false,
        )
        .await,
    ));
    let clock = GameClock::new(Default::default());
    let settings = SharedToolSettings::new(Default::default());
    let embedding = embedding_remote::EmbeddingSelector::new(
        ling_chat_notes::embedding::EmbeddingEngine::load(host.data.path(), false),
        settings.clone(),
        app.handle().clone(),
    );
    let state = crate::AppState::empty();
    state.fill(crate::state::InnerAppState {
        db: host.db.clone(),
        ai_service: service.clone(),
        chat: crate::state::ChatComponents {
            llm: slot.clone(),
            processor: Arc::new(MessageProcessor::new(
                Default::default(),
                clock.clone(),
                None,
            )),
            translator: Arc::new(crate::ai_service::translator::Translator::new(slot, false)),
        },
        game_clock: clock,
        script_channels: Default::default(),
        generation_lock: Default::default(),
        tool_registry: Arc::new(ToolRegistry::new()),
        tool_settings: settings,
        tool_rag: Arc::new(ToolRag::new(embedding.clone())),
        memory_recall: crate::ai_service::game_system::memory::recall::MemoryRecall::new(
            ling_chat_notes::embedding::EmbeddingEngine::load(host.data.path(), false),
        ),
        memory_llm: Default::default(),
        chat_cancel: Default::default(),
        embedding,
        embedding_warming: Default::default(),
        plugin_resources: Arc::new(NoPlugins),
        proactive_system: None,
        achievement_manager: Arc::new(tokio::sync::Mutex::new(
            crate::achievements::manager::AchievementManager::new(host.data.path()),
        )),

        screenshot_capture: Default::default(),
        auto_save_manager: Arc::new(tokio::sync::Mutex::new(AutoSaveManager::new(
            app.handle().clone(),
            host.db.clone(),
            service.clone(),
            Default::default(),
        ))),
        asr_state: Arc::new(crate::ai_service::asr::AsrState {
            session: Default::default(),
        }),
        god_agent: Some(Arc::new(crate::ai_service::god_agent::GodAgentCore::new(
            Default::default(),
            Arc::new(tokio::sync::RwLock::new(Some(transition_llm))),
            Default::default(),
            Default::default(),
        ))),
        skill_agent: Default::default(),
        chat_command_approvals: Default::default(),
        chat_file_change_approvals: Default::default(),
        chat_file_delete_approvals: Default::default(),
        background_commands: Default::default(),
        preview_task: Default::default(),
        script_task: Default::default(),
        pending_preview_restore: Default::default(),
    });
    app.manage(state);
    let character_dir = host.data.path().join("game_data/characters/test");
    std::fs::create_dir_all(&character_dir).unwrap();
    let settings = CharacterSettings {
        ai_name: "测试人物".into(),
        system_prompt: Some("一起看雨的伙伴".into()),
        tts_type: None,
        ..Default::default()
    };
    std::fs::write(
        character_dir.join("settings.yml"),
        serde_yaml::to_string(&settings).unwrap(),
    )
    .unwrap();
    role::ActiveModel {
        id: Set(0),
        name: Set("玩家".into()),
        role_type: Set(role::RoleType::User),
        identity_relations_seeded: Set(0),
        ..Default::default()
    }
    .insert(&host.db)
    .await
    .unwrap();
    let role = role::ActiveModel {
        name: Set("测试人物".into()),
        resource_folder: Set(Some("test".into())),
        role_type: Set(role::RoleType::Main),
        identity_relations_seeded: Set(0),
        ..Default::default()
    }
    .insert(&host.db)
    .await
    .unwrap();
    let save = SaveRepo::create_save(&host.db, "隔离播放测试")
        .await
        .unwrap();
    let handle = service.lock().await.game_status.clone();
    let background = host.data.path().join("game_data/backgrounds/rain.webp");
    std::fs::create_dir_all(background.parent().unwrap()).unwrap();
    std::fs::write(&background, b"fixture").unwrap();
    let mut value = draft();
    value["events"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"type":"background","imagePath":"rain.webp"}));
    value["chapters"]["balcony"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"type":"input","hint":"想说什么？"}));
    value["chapters"]["unvisited"] = json!([{"type":"narration","text":"未选择的未来事实"}]);
    validate_value(
        "story",
        &tools::SubmitStory.definition().function.parameters,
        &value,
    )
    .unwrap();
    let plan = tools::validate_plan(value, &host.db, host.data.path())
        .await
        .unwrap();
    let candidate;
    {
        let mut gs = handle.lock().await;
        gs.get_role(&host.db, role.id).await.unwrap();
        gs.onstage_role(role.id);
        gs.current_role_id = Some(role.id);
        gs.main_role_id = Some(role.id);
        gs.active_save_id = Some(save.id);
        gs.auto_story.enabled = true;
        gs.auto_story.phase = StoryPhase::Generating;
        gs.auto_story.request_id = Some("play-test".into());
        let generation = gs.preview_generation;
        assert!(runtime::apply_generation_result(
            &mut gs,
            generation,
            "play-test".into(),
            &CancellationToken::new(),
            Ok(plan)
        ));
        assert!(gs.line_list.is_empty());
        candidate = gs.auto_story.candidate.clone().unwrap();
    }
    let narrations = Arc::new(Mutex::new(Vec::<String>::new()));
    let captured = narrations.clone();
    app.listen("script:narration", move |event| {
        captured.lock().unwrap().push(event.payload().to_string());
    });
    let generation = handle.lock().await.preview_generation;
    for round in 1..=5 {
        let turn = runtime::before_turn(
            app.handle(),
            generation,
            Some(&candidate.id),
            "继续聊聊",
            &CancellationToken::new(),
        )
        .await;
        let gs = handle.lock().await;
        assert_eq!(
            gs.auto_story.candidate.as_ref().unwrap().transition_turns,
            round
        );
        assert_eq!(turn.enter_candidate.is_some(), round == 5);
        assert_eq!(
            gs.auto_story.phase,
            if round == 5 {
                StoryPhase::Entering
            } else {
                StoryPhase::Transition
            }
        );
        assert!(
            !gs.line_list
                .iter()
                .any(|line| line.content().contains("错误的组合"))
        );
    }
    assert_eq!(narrations.lock().unwrap().len(), 5);
    assert!(
        narrations
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .contains(&candidate.plan.entry_narration)
    );
    let transition_contexts = transition_requests.lock().unwrap();
    assert_eq!(transition_contexts.len(), 5);
    assert!(
        transition_contexts[4]["actual_context"]["recent_dialogue"]
            .to_string()
            .contains("第1轮")
    );
    assert_eq!(transition_contexts[4]["remaining_turns"], 0);
    drop(transition_contexts);
    {
        let mut gs = handle.lock().await;
        gs.take_temporary_memories();
        gs.script_status = Some(super::super::play::script_status(
            &candidate,
            role.id,
            host.data.path(),
        ));
    }
    let replies = Arc::new(Mutex::new(Vec::<Value>::new()));
    let backgrounds = Arc::new(Mutex::new(Vec::<Value>::new()));
    let captured = backgrounds.clone();
    app.listen("script:background", move |event| {
        captured
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });
    let captured = replies.clone();
    app.listen("ai:reply", move |event| {
        captured
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });
    let channels = app.state::<crate::AppState>().script_channels.clone();
    let simulated_ui = channels.clone();
    let input = tokio::spawn(async move {
        for text in ["去看看", "我想看看彩虹"] {
            loop {
                let mut channels = simulated_ui.lock().await;
                if let Some(tx) = channels
                    .choice_tx
                    .take()
                    .or_else(|| channels.input_tx.take())
                {
                    tx.send(text.into()).unwrap();
                    break;
                }
                drop(channels);
                tokio::task::yield_now().await;
            }
        }
    });
    let config = service.lock().await.config.clone();
    let mut ctx = ScriptContext {
        db: &host.db,
        data_dir: host.data.path(),
        app: app.handle(),
        game_status: handle.clone(),
        config: &config,
        llm: Some(&llm),
        channels: channels.clone(),
        is_preview: false,
        immediate_environment: None,
    };
    tokio::time::timeout(Duration::from_secs(20), async {
        let mut intro = EventsHandler::new(candidate.plan.events.clone(), "intro".into());
        while !intro.is_finished() {
            intro.process_next_event(&mut ctx).await.unwrap();
        }
        assert_eq!(intro.get_chapter_result(), "balcony");
        let mut chapter = EventsHandler::new(
            candidate.plan.chapter("balcony").unwrap().to_vec(),
            "balcony".into(),
        );
        while !chapter.is_finished() {
            chapter.process_next_event(&mut ctx).await.unwrap();
        }
        assert_eq!(chapter.get_chapter_result(), "end");
        input.await.unwrap();
    })
    .await
    .expect("播放连接不应阻塞");
    let gs = handle.lock().await;
    assert_eq!(
        std::path::Path::new(&gs.background),
        background.canonicalize().unwrap()
    );
    let backgrounds = backgrounds.lock().unwrap();
    assert_eq!(backgrounds.len(), 1);
    assert_eq!(backgrounds[0]["imagePath"], json!(gs.background));
    assert_eq!(
        gs.script_status.as_ref().unwrap().vars["visit"],
        json!("yes")
    );
    SaveRepo::sync_lines(&host.db, save.id, &gs.line_list, false)
        .await
        .unwrap();
    let saved = line::Entity::find().all(&host.db).await.unwrap();
    assert_eq!(saved.len(), gs.line_list.len());
    for text in ["去看看", "我想看看彩虹"] {
        assert!(
            saved
                .iter()
                .any(|line| line.content == text && line.attribute == line::LineAttribute::User)
        );
    }
    let spoken = saved
        .iter()
        .find(|line| line.attribute == line::LineAttribute::Assistant)
        .unwrap();
    assert!(spoken.content.contains("雨后的天空"));
    assert_eq!(spoken.thinking.as_deref(), Some("根据真实选择看雨"));
    assert!(
        saved
            .iter()
            .all(|line| !line.content.contains("未选择的未来事实")
                && !line.content.contains("临时剧情要求"))
    );
    assert!(!replies.lock().unwrap().is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let context = serde_json::to_string(&requests[0]).unwrap();
    assert!(context.contains("我想看看彩虹") && context.contains("结合玩家真实选择"));
    let channels = channels.lock().await;
    assert!(
        channels.choice_tx.is_none() && channels.input_tx.is_none() && !channels.choice_allow_free
    );
}
