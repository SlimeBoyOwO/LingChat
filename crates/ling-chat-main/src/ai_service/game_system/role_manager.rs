use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Result, anyhow};
use sea_orm::DatabaseConnection;

use crate::ai_service::game_system::memory::builder::MemoryBuilder;
use crate::ai_service::game_system::memory::notes::{self, RuntimeNote};
use crate::ai_service::game_system::memory::persistent::{
    MemoryRuntimeConfig, MemorySectionLimits, MemorySystemSnapshot, PersistentMemorySystem,
};
use crate::ai_service::game_system::player_identity::effective_user_alias;
use crate::ai_service::llm::LlmSlot;
use crate::ai_service::tts::VoiceMaker;
use crate::ai_service::tts::local::LocalTtsRuntime;
use crate::ai_service::types::{
    AffectionVector, CharacterSettings, GameLine, GameMemoryBank, GameRole, LlmMessage,
    NegativeVector, Player,
};
use crate::config::tts::TtsConfig;
use crate::db::entities::line::LineAttribute;
use crate::db::managers::memory_note_repo::MemoryNoteRepo;
use crate::db::managers::memory_repo::MemoryRepo;
use crate::db::managers::role_repo::RoleRepo;

/// 角色运行时管理器：维护当前活跃角色的内存状态。
pub struct GameRoleManager {
    pub loaded_roles: HashMap<i32, GameRole>,
    data_dir: PathBuf,
    pub db: DatabaseConnection,

    /// 记忆压缩专用 LLM 槽位（支持运行时热切换）。绑定上帝 Agent 的模型，
    /// 上帝 Agent 未配置时回退聊天主模型，由 `switch_llm` 一并热切换。
    /// 槽位本身始终存在，内部值为 None 时表示尚未配置模型。
    memory_llm: LlmSlot,
    /// 每个角色的 MemoryBank 后台压缩引擎（惰性构造）。
    /// 用 `Arc` 包装，便于在锁外 `await` 压缩时持有句柄（见 `memory_bank_handles`）。
    memory_bank_systems: HashMap<i32, Arc<PersistentMemorySystem>>,
    /// TTS 引擎配置（适配器 URL、音频格式等）。
    tts_config: TtsConfig,
    /// 本地 TTS 共享运行时（进程内引擎 + 路径 + 全局开关）。
    /// 转发给每个 VoiceMaker，使 `sbv2_local` 适配器可以惰性引导。
    local_tts: Option<LocalTtsRuntime>,
    /// 全局永久记忆开关（来自 `AppConfig::use_persistent_memory`）。
    use_persistent_memory: bool,
    /// 触发记忆摘要的新消息数（来自 `AppConfig::memory_update_interval`）。
    memory_update_interval: u32,
    /// 摘要时保留的最近消息数（来自 `AppConfig::memory_recent_window`）。
    memory_recent_window: u32,
    /// 各记忆段长度上限（来自 `AppConfig::memory_*_max_chars`），透传给压缩系统。
    memory_limits: MemorySectionLimits,
    /// 记忆窗口内没有 user 消息时，是否在裁切后的首条 assistant 前注入一条 user「继续」
    /// （来自 `AppConfig::memory_inject_continue_user`）。
    memory_inject_continue_user: bool,
    /// 角色服装覆盖（session store → register_role_by_id 时优先读取）
    clothes_overrides: HashMap<i32, String>,
    /// 角色对另一个角色的认知镜像（subject role id → target role id → 文本）。
    relations: HashMap<i32, HashMap<i32, String>>,
    /// 角色对各目标的初始好感度覆写（同一张关系表）。
    relation_affections: HashMap<i32, HashMap<i32, i32>>,
    /// 全部玩家角色 id；用于把玩家从 AI 角色链路里排除。 TODO：这里判断玩家逻辑比较唐，可以优化
    player_role_ids: HashSet<i32>,

    /// 台词历史失效代数：编辑/回滚/读档等原地改动时递增，
    /// 使下一次 `sync_memories` 退化为全量重建。
    history_epoch: Arc<AtomicU64>,
    /// 上次同步时的失效代数与台词条数，用于判断本次能否只重建新增台词涉及的角色。
    synced_epoch: u64,
    synced_line_count: usize,
}

impl GameRoleManager {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data_dir: PathBuf,
        db: DatabaseConnection,
        memory_llm: LlmSlot,
        tts_config: TtsConfig,
        local_tts: Option<LocalTtsRuntime>,
        use_persistent_memory: bool,
        memory_update_interval: u32,
        memory_recent_window: u32,
        memory_limits: MemorySectionLimits,
        memory_inject_continue_user: bool,
    ) -> Self {
        Self {
            loaded_roles: HashMap::new(),
            data_dir,
            db,
            memory_llm,
            memory_bank_systems: HashMap::new(),
            tts_config,
            local_tts,
            use_persistent_memory,
            memory_update_interval,
            memory_recent_window,
            memory_limits,
            memory_inject_continue_user,
            clothes_overrides: HashMap::new(),
            relations: HashMap::new(),
            relation_affections: HashMap::new(),
            player_role_ids: HashSet::new(),
            history_epoch: Arc::new(AtomicU64::new(0)),
            synced_epoch: 0,
            synced_line_count: 0,
        }
    }

    /// 设置角色服装覆盖（来自 session store，优先于 settings.yml 的默认值）。
    pub fn set_clothes_overrides(&mut self, overrides: HashMap<i32, String>) {
        self.clothes_overrides = overrides;
    }

    /// 热更新记忆压缩设置（设置页保存后调用）。
    /// 已创建的压缩系统共享同一份运行时参数，正在运行的后台任务也会读到新值。
    pub fn apply_memory_settings(
        &mut self,
        use_persistent_memory: bool,
        memory_update_interval: u32,
        memory_recent_window: u32,
        memory_limits: MemorySectionLimits,
        memory_inject_continue_user: bool,
    ) {
        self.use_persistent_memory = use_persistent_memory;
        self.memory_update_interval = memory_update_interval;
        self.memory_recent_window = memory_recent_window;
        self.memory_limits = memory_limits;
        self.memory_inject_continue_user = memory_inject_continue_user;
        let config = MemoryRuntimeConfig {
            enabled: use_persistent_memory,
            update_interval: memory_update_interval as usize,
            recent_window: memory_recent_window as usize,
            limits: memory_limits,
        };
        for system in self.memory_bank_systems.values() {
            system.apply_runtime_config(config);
        }
    }

    pub fn set_character_clothes_override(&mut self, role_id: i32, clothes: String) {
        self.clothes_overrides.insert(role_id, clothes);
    }

    pub fn remap_character_costume(&mut self, role_id: i32, old: &str, new: &str) {
        if self
            .clothes_overrides
            .get(&role_id)
            .is_some_and(|name| name == old)
        {
            self.clothes_overrides.insert(role_id, new.into());
        }
        if let Some(role) = self.loaded_roles.get_mut(&role_id)
            && role.current_clothes == old
        {
            role.current_clothes = new.into();
        }
    }

    /// 获取角色；若未加载则从 DB 惰性注册。
    pub async fn get_role(
        &mut self,
        db: &DatabaseConnection,
        role_id: i32,
    ) -> Result<&mut GameRole> {
        if !self.loaded_roles.contains_key(&role_id) {
            self.register_role_by_id(db, role_id).await?;
        }
        Ok(self.loaded_roles.get_mut(&role_id).expect("角色刚刚插入"))
    }

    pub fn get_loaded(&self, role_id: i32) -> Option<&GameRole> {
        self.loaded_roles.get(&role_id)
    }

    pub fn get_loaded_mut(&mut self, role_id: i32) -> Option<&mut GameRole> {
        self.loaded_roles.get_mut(&role_id)
    }

    /// 返回指定角色记忆库的"系统记忆文本"（ta的信息 / 约定 / 长期经历）。
    /// 记忆系统未启用或角色未加载时返回空字符串。供 memory.get_current 工具调用。
    pub async fn get_role_memory_text(&self, role_id: i32) -> String {
        match self.memory_bank_systems.get(&role_id) {
            Some(sys) if sys.is_enabled() => sys.get_memory_context_text().await,
            _ => String::new(),
        }
    }

    pub fn reset_roles(&mut self) {
        self.loaded_roles.clear();
        self.memory_bank_systems.clear();
        self.relations.clear();
        self.relation_affections.clear();
        // 角色全部卸载，下次同步从头全量重建
        self.synced_line_count = 0;
    }

    /// 该角色作为 subject 的认知；未加载时返回 None。
    pub fn relations_for(&self, role_id: i32) -> Option<&HashMap<i32, String>> {
        self.relations.get(&role_id)
    }

    /// 该角色对某目标的初始好感度覆写；没有覆写或角色未加载时返回 None。
    pub fn relation_affection_of_role(&self, role_id: i32, target_role_id: i32) -> Option<i32> {
        self.relation_affections
            .get(&role_id)
            .and_then(|map| map.get(&target_role_id))
            .copied()
    }

    /// 设置页保存关系后刷新会话镜像。
    pub fn set_role_relations(
        &mut self,
        role_id: i32,
        relations: HashMap<i32, String>,
        affections: HashMap<i32, i32>,
    ) {
        self.relations.insert(role_id, relations);
        self.relation_affections.insert(role_id, affections);
    }

    pub fn set_player_role_ids(&mut self, ids: Vec<i32>) {
        self.player_role_ids = ids.into_iter().collect();
    }

    pub fn is_player_role(&self, role_id: i32) -> bool {
        self.player_role_ids.contains(&role_id)
    }

    /// 0 是历史玩家哨兵，其余以角色类型判断。
    pub fn is_player_sender(&self, sender: Option<i32>) -> bool {
        match sender {
            Some(0) => true,
            Some(id) => self.is_player_role(id),
            None => false,
        }
    }

    pub fn clear_role_memory(&mut self, role_id: i32) {
        if let Some(role) = self.loaded_roles.get_mut(&role_id) {
            role.memory.clear();
            tracing::info!("角色 {} 的短期记忆已清除", role_id);
        } else {
            tracing::warn!("角色 {} 未在运行时加载，无法清除记忆", role_id);
        }
    }

    pub fn reactivate_all_voice_makers(&self) {
        for role in self.loaded_roles.values() {
            if let Some(vm) = &role.voice_maker {
                vm.reactivate();
            }
        }
        tracing::info!("所有角色 TTS 已重新启用");
    }

    /// 按 DB/settings.yml 的最新 TTS 配置重建**所有已加载角色**的 VoiceMaker。
    ///
    /// 历史页「生成语音」前的预热：保证配好 TTS 后第一次点击就能成功，覆盖三种
    /// 滞后场景——角色先于 TTS 配置注册（voice_maker 为 None）、provider 被禁用
    /// 等待后台恢复、设置被改但运行时对象未刷新。新配置下仍无 VoiceMaker 的
    /// （tts_type 为空）保持现状不动。返回刷新成功的角色数。
    pub async fn rebuild_voice_makers_from_db(&mut self, db: &DatabaseConnection) -> usize {
        let role_ids: Vec<i32> = self.loaded_roles.keys().copied().collect();
        let mut ok = 0usize;
        for role_id in role_ids {
            let settings =
                match RoleRepo::get_role_settings_by_id(db, &self.data_dir, role_id).await {
                    Ok(Some(s)) => s,
                    _ => continue,
                };
            let Some(vm) = build_voice_maker(
                &self.data_dir,
                &settings,
                &self.tts_config,
                self.local_tts.as_ref(),
            ) else {
                continue;
            };
            let Some(role) = self.loaded_roles.get_mut(&role_id) else {
                continue;
            };
            role.settings.tts_type = settings.tts_type.clone();
            role.settings.voice_lang = settings.voice_lang.clone();
            role.settings.voice_models = settings.voice_models.clone();
            role.voice_maker = Some(vm);
            ok += 1;
        }
        if ok > 0 {
            tracing::info!("生成语音预热：已按最新设置刷新 {} 个角色的 VoiceMaker", ok);
        }
        ok
    }

    pub fn clear_all_memories(&mut self) {
        for r in self.loaded_roles.values_mut() {
            r.memory.clear();
        }
        tracing::info!("所有角色的短期记忆已清除");
    }

    async fn register_role_by_id(&mut self, db: &DatabaseConnection, role_id: i32) -> Result<()> {
        let role = RoleRepo::get_role_by_id(db, role_id).await?;
        let role = role.ok_or_else(|| anyhow!("角色 ID {} 未在数据库中找到", role_id))?;
        if role.role_type == crate::db::entities::role::RoleType::Player {
            anyhow::bail!("玩家角色不能作为 AI 角色加载: {role_id}");
        }

        let settings = RoleRepo::get_role_settings_by_id(db, &self.data_dir, role.id).await?;
        let settings = settings.ok_or_else(|| anyhow!("角色 ID {} 的设置相关文件缺失", role_id))?;

        let display_name = settings.ai_name.clone();
        let resource_path = role.resource_folder.clone();
        let worldbook = settings
            .resource_path
            .as_deref()
            .and_then(|path| crate::ai_service::worldbook::Worldbook::load(Path::new(path)));

        let voice_maker = build_voice_maker(
            &self.data_dir,
            &settings,
            &self.tts_config,
            self.local_tts.as_ref(),
        );

        tracing::info!(
            "角色的服装各个优先级的设置如下：{}, {}, {}",
            self.clothes_overrides
                .get(&role.id)
                .map(|s| s.as_str())
                .unwrap_or("None"),
            settings.clothes_name.as_deref().unwrap_or("None"),
            "default"
        );

        // 服装优先级：session store 覆盖 → settings.yml 默认 → "default"
        let clothes = self
            .clothes_overrides
            .get(&role.id)
            .cloned()
            .or_else(|| settings.clothes_name.clone())
            .unwrap_or_else(|| "default".into());

        tracing::info!("角色 {} 的服装设置为：{}", role.id, clothes);

        // 角色认知与初始好感度覆写都存数据库，加载角色时一并取回会话镜像。
        let relation_rows = RoleRepo::load_relations(db, role.id).await?;
        let relations = relation_rows
            .iter()
            .filter(|(_, value)| !value.text.trim().is_empty())
            .map(|(target_role_id, value)| (*target_role_id, value.text.clone()))
            .collect::<HashMap<_, _>>();
        let affections = relation_rows
            .into_iter()
            .filter_map(|(target_role_id, value)| {
                value
                    .initial_affection
                    .map(|affection| (target_role_id, affection))
            })
            .collect::<HashMap<_, _>>();
        self.relations.insert(role.id, relations);
        self.relation_affections.insert(role.id, affections);

        let new_role = GameRole {
            role_id: Some(role.id),
            worldbook,
            display_name: Some(display_name),
            settings,
            resource_path,
            current_clothes: clothes,
            voice_maker,
            ..Default::default()
        };
        self.loaded_roles.insert(role.id, new_role);
        Ok(())
    }

    /// 调整角色好感度与负面情绪的内存值；角色未加载时返回 None。
    /// 持久化由调用方写入存档全局变量（见 `affection::var_key`）。
    /// 返回调整后的（好感六维, 负面六维）。
    pub fn adjust_affection(
        &mut self,
        role_id: i32,
        deltas: &[(String, i32)],
        negative_deltas: &[(String, i32)],
    ) -> Option<(AffectionVector, NegativeVector)> {
        let role = self.loaded_roles.get_mut(&role_id)?;
        for (dim, delta) in deltas {
            role.affection.add_delta(dim, *delta);
        }
        for (dim, delta) in negative_deltas {
            role.negative.add_delta(dim, *delta);
        }
        Some((role.affection, role.negative))
    }

    pub fn overlay_affections_from_vars(
        &mut self,
        vars: &HashMap<String, serde_json::Value>,
        player_role_id: Option<i32>,
    ) {
        for role in self.loaded_roles.values_mut() {
            let Some(rid) = role.role_id else {
                continue;
            };
            if let Some(state) =
                crate::ai_service::affection::resolve_var(vars, rid, player_role_id)
                    .and_then(crate::ai_service::affection::state_from_value)
            {
                role.affection = state.vector;
                role.negative = state.negative;
            } else {
                role.affection = Default::default();
                role.negative = Default::default();
            }
        }
    }

    /// 所有已加载角色的当前好感度状态（role_id 字符串键，便于 JSON 序列化）。
    pub fn loaded_affections(
        &self,
    ) -> HashMap<String, crate::ai_service::affection::AffectionState> {
        self.loaded_roles
            .iter()
            .filter_map(|(id, role)| {
                role.role_id.map(|_| {
                    (
                        id.to_string(),
                        crate::ai_service::affection::AffectionState {
                            total: role.affection.average(),
                            vector: role.affection,
                            negative: role.negative,
                        },
                    )
                })
            })
            .collect()
    }

    /// 通过 script_key/script_role_key 获取运行时角色。
    pub async fn get_role_by_script_keys(
        &mut self,
        db: &DatabaseConnection,
        script_key: &str,
        script_role_key: &str,
    ) -> Result<&mut GameRole> {
        let role = RoleRepo::get_role_by_script_keys(db, script_key, script_role_key)
            .await?
            .ok_or_else(|| {
                anyhow!(
                    "数据库中未找到角色：script_key={}, script_role_key={}，说明本角色所属剧本未初始化",
                    script_key, script_role_key
                )
            })?;
        self.get_role(db, role.id).await
    }

    /// 把一条台词涉及的 AI 角色加入集合；玩家角色不参与记忆同步。
    fn collect_involved_role_ids(&self, line: &GameLine, out: &mut HashSet<i32>) {
        if let Some(sid) = line.sender_role_id()
            && !self.is_player_sender(Some(sid))
        {
            out.insert(sid);
        }
        for rid in &line.perceived_role_ids {
            if !self.is_player_role(*rid) {
                out.insert(*rid);
            }
        }
    }

    /// 根据台词同步角色的状态和记忆。
    ///
    /// 若用户开启了永久记忆（`use_persistent_memory`），则会：
    /// 1. 检查是否触发后台压缩
    /// 2. 裁剪上下文窗口（避免无限膨胀）
    /// 3. 将 MemoryBank 文本合并到 system / user 消息中
    pub async fn sync_memories(
        &mut self,
        db: &DatabaseConnection,
        lines: &[GameLine],
        recent_n: Option<usize>,
        completed_turn: bool,
        player: &Player,
    ) -> Result<()> {
        let source_lines: &[GameLine] = match recent_n {
            Some(n) if n < lines.len() => &lines[lines.len() - n..],
            _ => lines,
        };
        // 收集涉及到的角色 ID；玩家角色（含历史 0 哨兵）不参与记忆同步。
        let mut involved_ids: HashSet<i32> = HashSet::new();
        for line in source_lines {
            self.collect_involved_role_ids(line, &mut involved_ids);
        }

        // 增量：只重建新增台词涉及的角色；历史被原地改动（编辑/回滚/读档）
        // 或回合收尾（压缩归档可能推进窗口）时全量。
        let epoch = self.history_epoch.load(Ordering::Acquire);
        let incremental =
            !completed_turn && epoch == self.synced_epoch && lines.len() >= self.synced_line_count;
        let scan_start = if incremental {
            self.synced_line_count
        } else {
            0
        };
        let mut fresh_ids: HashSet<i32> = HashSet::new();
        for line in &lines[scan_start..] {
            self.collect_involved_role_ids(line, &mut fresh_ids);
        }

        for rid in involved_ids {
            // 保证角色已加载
            let _ = self.get_role(db, rid).await?;

            // 阶段 1: 提取角色数据后释放借用，再惰性构造 MemoryBank 系统
            let (display_name, bank_clone, mb_enabled) = {
                let role = self.loaded_roles.get(&rid).expect("角色刚刚加载");
                let name = role
                    .display_name
                    .clone()
                    .unwrap_or_else(|| "AI".to_string());
                let bank = role.memory_bank.clone();
                let enabled = self.use_persistent_memory;
                (name, bank, enabled)
            };
            self.ensure_memory_bank_system(
                rid,
                &bank_clone,
                &display_name,
                mb_enabled,
                self.memory_update_interval as usize,
                self.memory_recent_window as usize,
                self.memory_limits,
            );

            // 阶段 2: MemoryBank 启用时 — 同步后台结果 + 触发压缩 + 获取记忆文本
            let (mb_exists, slice_start, memory_context) = {
                let sys = self.memory_bank_systems.get(&rid);
                match sys {
                    Some(s) if s.is_enabled() => {
                        // 非阻塞同步后台压缩结果
                        if let Some(role) = self.loaded_roles.get_mut(&rid) {
                            s.sync_to_role(role);
                        }
                        if completed_turn {
                            s.check_and_trigger_completed_turn(source_lines);
                        } else {
                            s.check_and_trigger_auto_update(source_lines);
                        }
                        let (start, context) = s.get_context_snapshot(source_lines).await;
                        (true, start, context)
                    },
                    Some(_) => (true, 0, String::new()),
                    None => (false, 0, String::new()),
                }
            };

            // 增量时无新台词涉及的角色无需重建上下文（MemoryBank 同步仍照常执行）
            if incremental && !fresh_ids.contains(&rid) {
                continue;
            }

            // 阶段 3: 裁剪 + 构建角色记忆
            let sliced: Vec<GameLine> = if slice_start > 0 && slice_start <= source_lines.len() {
                source_lines[slice_start..].to_vec()
            } else {
                source_lines.to_vec()
            };

            // 确保人设 SYSTEM 提示存在
            let has_prompt = Self::find_first_system_prompt(&sliced, rid).is_some();
            let mut final_sliced = sliced;
            if !has_prompt {
                match Self::find_first_system_prompt(source_lines, rid) {
                    Some(sp) => final_sliced.insert(0, sp.clone()),
                    None => {
                        // 剧本场景 NPC 本来就没有人设行，也不会触发 LLM 请求，
                        // 跳过上下文构建；只有当前角色缺人设才值得关注。
                        tracing::debug!("role_id={rid} 没有 SYSTEM 属性的台词，跳过记忆构建");
                        continue;
                    },
                }
            }

            let alias = self
                .loaded_roles
                .get(&rid)
                .map(|role| effective_user_alias(&role.settings, &player.user_name));
            let built = MemoryBuilder::new(rid)
                .with_continue_user(self.memory_inject_continue_user)
                .with_player_alias(alias)
                .with_player_role(player.player_role_id)
                .build(&final_sliced);

            // 阶段 4: 写入角色记忆
            if let Some(role) = self.loaded_roles.get_mut(&rid) {
                let use_mb = mb_exists && mb_enabled && !memory_context.is_empty();
                role.memory = if use_mb {
                    Self::merge_memory_bank_into_context(built, &memory_context)
                } else {
                    built
                };
            }
        }

        self.synced_epoch = epoch;
        self.synced_line_count = lines.len();
        Ok(())
    }

    // ── MemoryBank 集成方法 ──

    /// 台词历史即将重建；让所有进行中的摘要任务在提交时自动作废，
    /// 并让下一次 `sync_memories` 退化为全量重建。
    pub fn invalidate_memory_history(&self) {
        self.history_epoch.fetch_add(1, Ordering::AcqRel);
        for system in self.memory_bank_systems.values() {
            system.invalidate_history();
        }
    }

    /// 惰性构造角色的 `PersistentMemorySystem`。
    ///
    /// 调用方保证在 `enabled=true` 时槽位内已就绪 LLM（构造函数注入）。
    #[allow(clippy::too_many_arguments)]
    fn ensure_memory_bank_system(
        &mut self,
        role_id: i32,
        bank: &GameMemoryBank,
        display_name: &str,
        enabled: bool,
        update_interval: usize,
        recent_window: usize,
        limits: MemorySectionLimits,
    ) {
        if self.memory_bank_systems.contains_key(&role_id) {
            return;
        }
        // 仅在 enabled 但 LLM 槽位为空时告警（正常启动流程不应到达）
        if self
            .memory_llm
            .try_read()
            .map(|g| g.is_none())
            .unwrap_or(true)
        {
            if enabled {
                tracing::warn!(
                    "MemoryBank: role_id={} 永久记忆已开启但 LLM 槽位为空",
                    role_id
                );
            }
            return;
        }
        self.memory_bank_systems.insert(
            role_id,
            Arc::new(PersistentMemorySystem::new(
                role_id,
                bank,
                self.memory_llm.clone(),
                enabled,
                update_interval,
                recent_window,
                limits,
                display_name,
            )),
        );
    }

    /// 从 DB 加载 MemoryBank 到运行时缓存。应在 "载入存档" 时调用。
    pub async fn load_memory_banks_from_db(
        &mut self,
        db: &DatabaseConnection,
        save_id: i32,
        role_ids: Option<&[i32]>,
    ) -> Result<()> {
        let memories = MemoryRepo::get_memories(db, save_id, None).await?;

        // 每个 role 取最新（id 最大）的记录
        let mut best: HashMap<i32, (i32, serde_json::Value)> = HashMap::new();
        for m in &memories {
            let Some(rid) = m.role_id else { continue };
            let mid = m.id;
            if !best.contains_key(&rid) || mid > best[&rid].0 {
                best.insert(
                    rid,
                    (mid, serde_json::from_str(&m.info).unwrap_or_default()),
                );
            }
        }

        let target_ids: Vec<i32> = match role_ids {
            Some(ids) => ids.to_vec(),
            None => best.keys().copied().collect(),
        };

        for rid in target_ids {
            let _ = self.get_role(db, rid).await?;

            // 更新 role.memory_bank（DB → 内存）
            if let Some((_, info)) = best.get(&rid)
                && let Ok(mb) = serde_json::from_value::<GameMemoryBank>(info.clone())
                && let Some(role) = self.loaded_roles.get_mut(&rid)
            {
                role.memory_bank = mb.clone();
            }

            // 提取数据（释放借用后传递给 ensure）
            let (bank, display_name, enabled) = {
                let role = self.loaded_roles.get(&rid).expect("角色刚刚加载");
                (
                    role.memory_bank.clone(),
                    role.display_name
                        .clone()
                        .unwrap_or_else(|| "AI".to_string()),
                    self.use_persistent_memory,
                )
            };
            self.ensure_memory_bank_system(
                rid,
                &bank,
                &display_name,
                enabled,
                self.memory_update_interval as usize,
                self.memory_recent_window as usize,
                self.memory_limits,
            );

            // 若已有压缩系统且 DB 有数据，同步重置
            if let Some((_, info)) = best.get(&rid)
                && let Ok(mb) = serde_json::from_value::<GameMemoryBank>(info.clone())
                && let Some(sys) = self.memory_bank_systems.get(&rid)
            {
                sys.reset_from(&mb).await;
            }
        }
        Ok(())
    }

    /// 用最新角色配置更新已加载角色的 TTS 设置，并立即重建 VoiceMaker。
    ///
    /// 返回角色当前是否已经加载；未加载时磁盘配置仍会在下次注册角色时生效。
    pub fn update_role_voice_settings(
        &mut self,
        role_id: i32,
        settings: &CharacterSettings,
    ) -> bool {
        if !self.loaded_roles.contains_key(&role_id) {
            tracing::info!("角色 {} 尚未加载，TTS 设置将在下次加载时生效", role_id);
            return false;
        }

        let voice_maker = build_voice_maker(
            &self.data_dir,
            settings,
            &self.tts_config,
            self.local_tts.as_ref(),
        );
        let voice_maker_ready = voice_maker.is_some();

        let role = self
            .loaded_roles
            .get_mut(&role_id)
            .expect("更新 TTS 设置时已加载的角色消失了");
        role.settings.tts_type = settings.tts_type.clone();
        role.settings.voice_lang = settings.voice_lang.clone();
        role.settings.voice_models = settings.voice_models.clone();
        role.voice_maker = voice_maker;

        tracing::info!(
            "角色 {} TTS 已实时刷新: type={}, lang={}, ready={}",
            role_id,
            role.settings.tts_type.as_deref().unwrap_or(""),
            role.settings.voice_lang.as_deref().unwrap_or(""),
            voice_maker_ready,
        );
        true
    }

    /// 仅替换目标角色的世界书；下一轮组装上下文时读取，已生成的请求副本不变。
    pub fn update_role_worldbook(
        &mut self,
        role_id: i32,
        book: Option<crate::ai_service::worldbook::Worldbook>,
    ) -> bool {
        let Some(role) = self.loaded_roles.get_mut(&role_id) else {
            return false;
        };
        role.worldbook = book;
        true
    }

    /// 刷新已加载角色的形象配置和主对话立绘、气泡布局。
    ///
    /// 这些字段必须一起拷：内存里的 `role.settings` 是之后
    /// `init_game` / 切角色时 `onstage_roles` 的数据源，漏拷会让保存后的
    /// 显示方式在下一次 init 时被打回旧值。
    pub fn update_role_visual_settings(
        &mut self,
        role_id: i32,
        settings: &CharacterSettings,
    ) -> bool {
        let Some(role) = self.loaded_roles.get_mut(&role_id) else {
            tracing::info!("角色 {} 尚未加载，Live2D 设置将在下次加载时生效", role_id);
            return false;
        };
        role.settings.live2d = settings.live2d.clone();
        role.settings.avatar_mode = settings.avatar_mode.clone();
        role.settings.avatar_mode_p = settings.avatar_mode_p.clone();
        role.settings.pet_frameless = settings.pet_frameless;
        role.settings.scale = settings.scale;
        role.settings.offset_x = settings.offset_x;
        role.settings.offset_y = settings.offset_y;
        role.settings.scale_p = settings.scale_p;
        role.settings.offset_x_p = settings.offset_x_p;
        role.settings.offset_y_p = settings.offset_y_p;
        role.settings.bubble_top = settings.bubble_top;
        role.settings.bubble_left = settings.bubble_left;
        role.settings.clothes = settings.clothes.clone();
        role.settings.clothes_name = settings.clothes_name.clone();
        role.settings.body_part = settings.body_part.clone();
        true
    }

    /// 刷新已加载角色的提示词/称呼相关字段；返回是否发生了实际变化。
    pub fn update_role_prompt_settings(
        &mut self,
        role_id: i32,
        settings: &CharacterSettings,
    ) -> bool {
        let Some(role) = self.loaded_roles.get_mut(&role_id) else {
            return false;
        };
        let changed = role.settings.ai_name != settings.ai_name
            || role.settings.ai_subtitle != settings.ai_subtitle
            || role.settings.user_name != settings.user_name
            || role.settings.user_subtitle != settings.user_subtitle
            || role.settings.system_prompt != settings.system_prompt
            || role.settings.system_prompt_example != settings.system_prompt_example
            || role.settings.system_prompt_example_old != settings.system_prompt_example_old;
        if changed {
            role.settings.ai_name = settings.ai_name.clone();
            role.settings.ai_subtitle = settings.ai_subtitle.clone();
            role.settings.user_name = settings.user_name.clone();
            role.settings.user_subtitle = settings.user_subtitle.clone();
            role.settings.system_prompt = settings.system_prompt.clone();
            role.settings.system_prompt_example = settings.system_prompt_example.clone();
            role.settings.system_prompt_example_old = settings.system_prompt_example_old.clone();
        }
        role.settings.initial_affection = settings.initial_affection;
        changed
    }

    /// 更新已加载角色的语音语言并重新初始化其 VoiceMaker。
    pub fn update_role_voice_lang(&mut self, role_id: i32, lang: &str) {
        let Some(role) = self.loaded_roles.get_mut(&role_id) else {
            tracing::warn!("update_role_voice_lang: 角色 {} 未加载", role_id);
            return;
        };

        // 同步角色 settings 中的 voice_lang
        role.settings.voice_lang = Some(lang.to_string());

        let Some(vm) = role.voice_maker.as_mut() else {
            tracing::info!("角色 {} 无 VoiceMaker，仅更新设置项", role_id);
            return;
        };

        let tts_type = role.settings.tts_type.clone().unwrap_or_default();
        if tts_type.is_empty() {
            tracing::warn!("角色 {} 未设置 tts_type，无法切换语言", role_id);
            return;
        }

        // OpenTTS 音色标识：角色级优先，留空由 VoiceMaker 回退到全局配置
        let voice_cfg = role.settings.voice_models.clone().unwrap_or_default();
        let name = role.settings.ai_name.clone();

        vm.update_lang_and_refresh(&voice_cfg, &tts_type, &name, lang);
    }

    pub async fn persist_memory_banks_to_db(
        &mut self,
        db: &DatabaseConnection,
        save_id: i32,
        role_ids: Option<&[i32]>,
        lines: &[GameLine],
    ) -> Result<bool> {
        // 先同步所有压缩系统的最新状态
        for rid in self.loaded_roles.keys().copied().collect::<Vec<_>>() {
            if let Some(sys) = self.memory_bank_systems.get(&rid)
                && let Some(role) = self.loaded_roles.get_mut(&rid)
            {
                sys.sync_to_role(role);
            }
        }

        let target_ids: Vec<i32> = match role_ids {
            Some(ids) => ids.to_vec(),
            None => self.loaded_roles.keys().copied().collect(),
        };

        let mut wrote_notes = false;
        for rid in target_ids {
            if let Some(role) = self.loaded_roles.get(&rid) {
                let info = serde_json::to_string(&role.memory_bank)?;
                MemoryRepo::upsert_memory(db, save_id, rid, &info, None).await?;
            }
            if let Some(sys) = self.memory_bank_systems.get(&rid)
                && let Some((records, revision)) = sys.pending_note_records(save_id, lines)
            {
                wrote_notes |= !records.is_empty();
                MemoryNoteRepo::replace_save_notes(db, save_id, rid, &records).await?;
                sys.mark_notes_persisted(save_id, revision);
            }
        }
        Ok(wrote_notes)
    }

    /// 读档后把各角色的存档级笔记装入运行时缓存，需在台词表就位后调用。
    pub async fn load_memory_notes_from_db(
        &self,
        db: &DatabaseConnection,
        save_id: i32,
        lines: &[GameLine],
    ) -> Result<()> {
        for (&rid, sys) in &self.memory_bank_systems {
            let rows = MemoryNoteRepo::list_save_notes(db, save_id, rid).await?;
            sys.load_notes(save_id, notes::from_rows(rows, lines));
        }
        Ok(())
    }

    pub fn memory_system(&self, role_id: i32) -> Option<Arc<PersistentMemorySystem>> {
        self.memory_bank_systems.get(&role_id).cloned()
    }

    /// 某角色运行时缓存的存档级笔记；运行时不存在时为 `None`。
    pub fn memory_notes(&self, role_id: i32) -> Option<Vec<RuntimeNote>> {
        self.memory_bank_systems
            .get(&role_id)
            .map(|sys| sys.notes_snapshot())
    }

    /// 将 MemoryBank 作为独立、低优先级的历史资料消息插入上下文。
    /// 角色人设和用户消息均保持原样，避免历史摘要冒充当前用户输入或覆盖人设。
    fn merge_memory_bank_into_context(
        memory: Vec<LlmMessage>,
        memory_context: &str,
    ) -> Vec<LlmMessage> {
        let mut out = memory;
        let memory_context = memory_context.trim();
        if memory_context.is_empty()
            || out
                .iter()
                .any(|message| message.role == "system" && message.content == memory_context)
        {
            return out;
        }

        let insert_at = out
            .iter()
            .take_while(|message| message.role == "system")
            .count();
        out.insert(insert_at, LlmMessage::system(memory_context));
        out
    }

    // ── 内部辅助方法（已有，未修改） ──

    fn find_first_system_prompt(lines: &[GameLine], role_id: i32) -> Option<&GameLine> {
        lines.iter().find(|l| {
            matches!(l.attribute(), LineAttribute::System) && l.sender_role_id() == Some(role_id)
        })
    }

    /// 提供给 memory_builder 之外的工具：把 `memory` 合并成 `[{role,content}, ...]` 的 serde 形式。
    pub fn memory_as_json(&self, role_id: i32) -> Option<Vec<LlmMessage>> {
        self.loaded_roles.get(&role_id).map(|r| r.memory.clone())
    }

    /// 取某角色永久记忆运行时的**只读**快照（供前端的记忆调试页）。
    ///
    /// 返回 `None` 只表示"运行时不存在"：全局开关关闭时运行时**仍会创建**
    /// （只是 `enabled == false`），因此那种情况返回 `Some`；运行时缺失通常
    /// 是 LLM 槽位为空（`ensure_memory_bank_system` 会直接早退、不插入条目）。
    pub async fn memory_debug(
        &self,
        role_id: i32,
        lines: &[GameLine],
    ) -> Option<MemorySystemSnapshot> {
        let system = self.memory_bank_systems.get(&role_id)?;
        Some(system.debug_snapshot(lines).await)
    }

    /// 运行时是否存在；存在时返回其 `enabled`。给列表用的廉价查询（不做快照）。
    pub fn memory_runtime_enabled(&self, role_id: i32) -> Option<bool> {
        self.memory_bank_systems
            .get(&role_id)
            .map(|s| s.is_enabled())
    }

    /// 取出所有永久记忆运行时的 `Arc` 句柄（廉价克隆）。
    ///
    /// 给「短锁取句柄 → 锁外 await 压缩」的调用方用：这样等待压缩（若干次 LLM
    /// 调用）期间不必一直持有 `game_status` 锁、冻住前端。配合
    /// `PersistentMemorySystem::compress_if_needed` 使用。
    pub fn memory_bank_handles(&self) -> Vec<Arc<PersistentMemorySystem>> {
        self.memory_bank_systems.values().cloned().collect()
    }

    /// 对所有已加载、开了永久记忆的角色：达到压缩阈值就同步压一次并**等它完成**，
    /// 未达阈值的直接跳过。返回实际触发压缩的角色数（0 = 全都无需压缩）。
    ///
    /// 用于「请求 LLM 前把记忆追平」这类需要确定性时机的场景。会 `await` 若干次
    /// LLM 调用，**不要在持有 `game_status` 锁时调用**；压缩失败会提前返回
    /// （指针不推进），不会死等。
    pub async fn compress_memories_if_needed(&self, lines: &[GameLine]) -> usize {
        let role_ids: Vec<i32> = self.memory_bank_systems.keys().copied().collect();
        let mut triggered = 0usize;
        for role_id in role_ids {
            if let Some(system) = self.memory_bank_systems.get(&role_id)
                && system.compress_if_needed(lines).await
            {
                triggered += 1;
            }
        }
        triggered
    }

    /// 把所有已加载角色的永久记忆压缩指针回拨到 `idx`（各自仅当指针在其之后）。
    /// 编辑台词历史后调用：让被编辑区间重新进入渲染窗口、下次压缩重新摘要。
    pub async fn rewind_memory_pointers(&self, idx: usize) {
        let role_ids: Vec<i32> = self.memory_bank_systems.keys().copied().collect();
        for role_id in role_ids {
            if let Some(system) = self.memory_bank_systems.get(&role_id) {
                system.rewind_pointer(idx).await;
            }
        }
    }
}

/// 根据 `CharacterSettings.tts_type` 与 `voice_models` 构造角色的 `VoiceMaker`。
///
/// 未启用 TTS / 配置缺失时返回 `None`。对应 Python `GameRole` 构造时调用
/// `voice_maker = VoiceMaker(...)`。
pub(crate) fn build_voice_maker(
    data_dir: &Path,
    settings: &CharacterSettings,
    tts_config: &TtsConfig,
    local_tts: Option<&LocalTtsRuntime>,
) -> Option<VoiceMaker> {
    let tts_type = settings.tts_type.as_deref().unwrap_or("").trim();
    if tts_type.is_empty() {
        return None;
    }
    // OpenTTS 音色标识：角色级 voice_models.opentts_voice 优先，
    // 留空时由 VoiceMaker 回退到全局 TTS 配置（tts.opentts_voice）
    let voice_cfg = settings.voice_models.clone().unwrap_or_default();

    let audio_format = tts_config.audio_format.clone();
    let lang = settings
        .voice_lang
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(&tts_config.voice_lang)
        .to_string();

    let temp_dir = data_dir.join("voice");
    let mut vm = VoiceMaker::new(temp_dir, audio_format, tts_config.clone());
    vm.set_local_runtime(local_tts.cloned());
    vm.set_lang(&lang);
    vm.set_voice_dialect(settings.voice_dialect.clone());
    match vm.set_tts_settings(&voice_cfg, tts_type, &settings.ai_name) {
        Ok(()) => Some(vm),
        Err(e) => {
            tracing::warn!("VoiceMaker 初始化失败: {e}");
            None
        },
    }
}
