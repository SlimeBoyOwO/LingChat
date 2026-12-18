use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use sea_orm::DatabaseConnection;
use tokio::sync::Mutex;

use crate::ai_service::config::AIServiceConfig;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::memory::persistent::MemorySectionLimits;
use crate::ai_service::game_system::player_identity::bootstrap::resolve_player_bootstrap;
use crate::ai_service::game_system::role_manager::GameRoleManager;
use crate::ai_service::game_system::script_engine::ScriptManager;
use crate::ai_service::llm::LlmSlot;
use crate::ai_service::tts::local::LocalTtsRuntime;
use crate::ai_service::types::{CharacterSettings, GameLine, LineAttributeExt, LineBase};
use crate::config::tts::TtsConfig;
use crate::db::entities::line::LineAttribute;
use crate::db::managers::save_letter_repo::SaveLetterRepo;
use crate::utils::prompt::{PromptOptions, sys_prompt_builder_with_player};

/// AI 服务：承载 `GameStatus` 与会话级配置。
pub struct AIService {
    pub db: DatabaseConnection,
    pub data_dir: PathBuf,
    pub game_status: Arc<Mutex<GameStatus>>,
    pub config: AIServiceConfig,

    pub init_character_id: Option<i32>, // 注释：这个是用于标记游戏状态初始化角色的
    pub prompt_options: Option<PromptOptions>, // 记录角色提示词构成方式选项

    /// Script/story mode engine: discovers and runs scripts.
    pub script_manager: ScriptManager,
}

impl AIService {
    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        db: DatabaseConnection,
        data_dir: PathBuf,
        memory_llm: LlmSlot,
        tts_config: TtsConfig,
        local_tts: Option<LocalTtsRuntime>,
        use_persistent_memory: bool,
        memory_update_interval: u32,
        memory_recent_window: u32,
        memory_limits: MemorySectionLimits,
        memory_inject_continue_user: bool,
    ) -> Self {
        // Initialize the event handler registry before any script is run
        crate::ai_service::game_system::script_engine::init_event_registry();

        let role_manager = GameRoleManager::new(
            data_dir.clone(),
            db.clone(),
            memory_llm,
            tts_config,
            local_tts,
            use_persistent_memory,
            memory_update_interval,
            memory_recent_window,
            memory_limits,
            memory_inject_continue_user,
        );
        let game_status = Arc::new(Mutex::new(GameStatus::new(role_manager)));
        let script_manager = ScriptManager::new(&data_dir);
        Self {
            db,
            data_dir,
            game_status,
            config: AIServiceConfig::default(),
            init_character_id: None,
            prompt_options: None,
            script_manager,
        }
    }

    pub async fn set_clothes_overrides(&mut self, overrides: HashMap<i32, String>) {
        let mut gs = self.game_status.lock().await;
        gs.role_manager.set_clothes_overrides(overrides);
    }

    pub async fn init_game_intro_character(
        &mut self,
        character_id: Option<i32>,
        prompt_options: PromptOptions,
    ) -> Result<()> {
        self.init_character_id = character_id;
        self.prompt_options = Some(prompt_options);

        let default_prompt =
            "你的信息被设置错误了，请你在接下来的对话中提示用户检查配置信息".to_string();

        let cid = match character_id {
            Some(v) => v,
            None => {
                tracing::error!("初始化游戏主角失败，未指定角色ID。");
                return Ok(());
            },
        };

        tracing::info!("正在初始化的角色id是: {:?}", cid);

        let mut gs = self.game_status.lock().await;

        let settings = gs
            .role_manager
            .get_role(&self.db, cid)
            .await?
            .settings
            .clone();

        if let Ok(ids) =
            crate::db::managers::role_repo::RoleRepo::get_player_role_ids(&self.db).await
        {
            gs.role_manager.set_player_role_ids(ids);
        }
        let boot = resolve_player_bootstrap(&self.db, &self.data_dir, &gs, &settings).await;

        let ai_prompt = sys_prompt_builder_with_player(
            &boot.alias,
            &settings.ai_name.clone(),
            &boot.player_block,
            &settings.system_prompt.clone().unwrap_or(default_prompt),
            settings.system_prompt_example.clone().as_deref(),
            settings.system_prompt_example_old.clone().as_deref(),
            prompt_options,
        );

        boot.apply_to(&mut gs);

        // 此处是初始角色被注册的地方
        let _ = gs.get_role(&self.db, cid).await?;
        gs.current_role_id = Some(cid);
        gs.onstage_role(cid);
        gs.main_role_id = Some(cid);

        // 若恢复的服装不是默认服装，生成换装旁白
        let clothes = gs
            .role_manager
            .get_loaded(cid)
            .map(|r| r.current_clothes.clone())
            .unwrap_or_default();
        tracing::info!("外部获取的当前服装是: {:?}", clothes);
        if clothes != "default" && !clothes.is_empty() {
            let _ = gs
                .add_character_clothes_change_line(&self.db, cid, &clothes)
                .await;
        }

        let system_line = LineBase {
            content: ai_prompt.clone(),
            attribute: LineAttributeExt(LineAttribute::System),
            sender_role_id: Some(cid),
            display_name: Some(settings.ai_name.clone()),
            ..Default::default()
        };
        gs.add_line(&self.db, system_line).await?;

        Ok(())
    }

    pub async fn init_game_status(
        &mut self,
        cid: Option<i32>,
        prompt_options: PromptOptions,
    ) -> Result<()> {
        self.clear_game_status().await;
        self.init_game_intro_character(cid, prompt_options).await?;
        Ok(())
    }

    /// 播种初始好感
    pub async fn seed_initial_affection(&mut self, cid: i32) -> Result<()> {
        let mut gs = self.game_status.lock().await;
        let player_role_id = gs.player.player_role_id;
        gs.seed_player_affection(&self.db, cid, player_role_id)
            .await?;
        Ok(())
    }

    pub async fn reset_game_status(&mut self) -> Result<()> {
        self.clear_game_status().await;
        let prompt_options = match self.prompt_options {
            None => PromptOptions {
                output_sec_lang: true,
                no_emotion_limit: true,
            },
            Some(p) => p,
        };
        self.init_game_intro_character(self.init_character_id, prompt_options)
            .await?;
        if let Some(cid) = self.init_character_id {
            self.seed_initial_affection(cid).await?;
        }
        Ok(())
    }

    async fn clear_game_status(&mut self) {
        let mut gs = self.game_status.lock().await;
        gs.role_manager.invalidate_memory_history();
        gs.role_manager.reset_roles();
        gs.line_list.clear();
        gs.onstage_role_ids.clear();
        gs.present_role_ids.clear();
        gs.entry_greeting_done = false;
        gs.player = Default::default();
        gs.active_save_id = None;
        gs.player_read_anchor = None;
        gs.letters.clear();
        // 好感度会话边界：存档全局变量里的 `affection.{role_id}` 是「上一个会话/存档」
        gs.global_variables.clear();
        gs.affection_eval_cursor = 0;
        gs.clear_pending_recent_memories();
        gs.clear_pending_temporary_memories();
        gs.clear_pending_tool_hint();
        gs.pending_choice = None;
        gs.pending_input = None;
        // 会话边界代号：切换角色 / 读档 / 清空对话都会清空 GameStatus 并重建，
        gs.preview_generation = gs.preview_generation.wrapping_add(1);
        gs.session_generation = gs.session_generation.wrapping_add(1);
    }

    /// 载入存档台词并恢复 MemoryBank。
    pub async fn load_lines(
        &mut self,
        lines: Vec<GameLine>,
        main_role_id: i32,
        save_id: Option<i32>,
    ) -> Result<()> {
        {
            let mut gs = self.game_status.lock().await;
            gs.role_manager.invalidate_memory_history();
            gs.clear_pending_recent_memories();
            gs.clear_pending_temporary_memories();
            gs.clear_pending_tool_hint();
            gs.line_list = lines;
            gs.preview_generation = gs.preview_generation.wrapping_add(1);
            gs.session_generation = gs.session_generation.wrapping_add(1);
            if let Some(sid) = save_id {
                gs.active_save_id = Some(sid);
                gs.letters = SaveLetterRepo::list_ids(&self.db, sid)
                    .await
                    .unwrap_or_else(|e| {
                        tracing::warn!("读取存档信纸失败: {e}");
                        Vec::new()
                    });
            } else {
                gs.letters.clear();
            }
            gs.refresh_memories(&self.db).await?;
            if let Some(sid) = save_id {
                let gs = &mut *gs;
                if let Err(e) = gs
                    .role_manager
                    .load_memory_notes_from_db(&self.db, sid, &gs.line_list)
                    .await
                {
                    tracing::warn!("读取角色笔记失败: {e}");
                }
            }
            let _ = gs.get_role(&self.db, main_role_id).await?;
            gs.current_role_id = Some(main_role_id);
            gs.main_role_id = Some(main_role_id);
        }
        Ok(())
    }

    /// 落盘永久记忆，返回本次是否写入了新的存档笔记。
    pub async fn persist_memory_banks(&mut self, save_id: i32) -> Result<bool> {
        let mut guard = self.game_status.lock().await;
        let gs = &mut *guard;
        gs.role_manager
            .persist_memory_banks_to_db(&self.db, save_id, None, &gs.line_list)
            .await
    }

    /// 从 DB 恢复所有 MemoryBank 到对应已加载角色，并惰性创建压缩系统。
    pub async fn restore_memory_banks(&mut self, save_id: i32) -> Result<()> {
        self.game_status
            .lock()
            .await
            .role_manager
            .load_memory_banks_from_db(&self.db, save_id, None)
            .await
    }

    pub async fn get_role_settings_by_id(&self, role_id: i32) -> Result<CharacterSettings> {
        Ok(self
            .game_status
            .lock()
            .await
            .role_manager
            .get_role(&self.db, role_id)
            .await?
            .settings
            .clone())
    }
}

/// 在 Tauri managed state 中共享的句柄。
pub type SharedAIService = Arc<Mutex<AIService>>;
