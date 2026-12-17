//! 上帝 Agent 核心：配置持有、任务运行与两个共享判定。
//!
//! 这里是各能力共用的基础设施：LLM 槽位、配置、工具注册表，加上「该不该激活」
//! 与「NPC 轮数还有没有额度」。具体能力（选人、好感度）各自在自己的模块里，
//! 副作用的落地在 `ai_service::tools::builtin::god_agent` 的工具里。

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use tauri::AppHandle;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::player_identity::resolve::RelationSource;
use crate::ai_service::game_system::player_identity::resolve_relation;
use crate::ai_service::god_agent::config::{GodAgentConfig, GodTier};
use crate::ai_service::god_agent::director::DirectorAgent;
use crate::ai_service::god_agent::task::DirectorTaskManager;
use crate::ai_service::llm::{LlmSlot, slot_snapshot};
use crate::ai_service::tools::agent::{AgentOutput, AgentTask, run_tool_agent};
use crate::ai_service::tools::builtin::god_agent::god_agent_registry;
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::GameLine;
use crate::db::entities::line::LineAttribute;

pub struct GodAgentCore {
    /// 高级档 LLM 槽位（插件指定高级档的后台导演任务），支持运行时热切换。
    pub llm: LlmSlot,
    /// 中级档 LLM 槽位（好感度评估、拍照构图、导演对话、后台导演任务默认档）。
    pub medium_llm: LlmSlot,
    /// 初级档 LLM 槽位（多人选人、工具推荐）。
    pub basic_llm: LlmSlot,
    /// 运行配置（支持运行时热更新：save_settings 保存 god_agent/affection
    /// 相关设置后立即生效，无需重启；读写走 RwLock 快照）。
    pub config: std::sync::RwLock<GodAgentConfig>,
    /// 决策工具的专用注册表，与聊天注册表隔离（不进工具权限页）。
    registry: Arc<ToolRegistry>,
    /// 交互会话分支：导演。会话状态封在分支内部，中枢只存这一个字段。
    pub director: DirectorAgent,
    /// 插件发起的后台导演任务，档位由插件在请求里指定。单槽位、仅内存。
    pub tasks: DirectorTaskManager,
}

impl GodAgentCore {
    pub fn new(
        basic_llm: LlmSlot,
        medium_llm: LlmSlot,
        llm: LlmSlot,
        config: GodAgentConfig,
    ) -> Self {
        let registry = Arc::new(god_agent_registry());
        Self {
            director: DirectorAgent::new(medium_llm.clone(), registry.clone()),
            tasks: DirectorTaskManager::new(),
            llm,
            medium_llm,
            basic_llm,
            config: std::sync::RwLock::new(config),
            registry,
        }
    }

    /// 运行时热更新配置（save_settings 保存相关设置后调用）。
    pub fn update_config(&self, config: GodAgentConfig) {
        *self.config.write().expect("上帝 Agent 配置锁中毒") = config.clone();
        tracing::info!(
            "[GodAgent] 配置已热更新: affection_enabled={}, eval_interval={}, recent_window={}, max_consecutive_npc={}",
            config.affection_enabled,
            config.affection_eval_interval,
            config.recent_window,
            config.max_consecutive_npc,
        );
    }

    /// 配置快照（读锁拷贝；GodAgentConfig 是小值类型，拷贝开销可忽略）。
    pub fn config_snapshot(&self) -> GodAgentConfig {
        self.config.read().expect("上帝 Agent 配置锁中毒").clone()
    }

    pub fn slot(&self, tier: GodTier) -> &LlmSlot {
        match tier {
            GodTier::Basic => &self.basic_llm,
            GodTier::Medium => &self.medium_llm,
            GodTier::Advanced => &self.llm,
        }
    }

    /// 取对应档位的 LLM 槽位快照后无头运行一个任务。
    pub async fn run_task(
        &self,
        tier: GodTier,
        task: &AgentTask,
        app: &AppHandle,
    ) -> Result<AgentOutput> {
        let llm = slot_snapshot(self.slot(tier))
            .await
            .ok_or_else(|| anyhow!("上帝Agent LLM 未配置"))?;
        run_tool_agent(&llm, &self.registry, task, Some(app.clone())).await
    }

    // ============================================================
    // 共享判定
    // ============================================================

    /// 判断上帝 Agent 是否应在当前场景下激活。
    ///
    /// 条件：
    /// - 自由对话模式（`script_status.is_none()`）
    /// - 在场角色数 > 1（含玩家，即玩家 + 至少 1 个 NPC）
    pub fn should_activate(&self, gs: &GameStatus) -> bool {
        gs.script_status.is_none() && gs.present_role_ids.len() > 1
    }

    /// 连续 NPC 发言轮数是否仍在配置上限内。到顶后应由调用方交还玩家。
    pub fn within_npc_budget(&self, consecutive_npc_rounds: usize) -> bool {
        consecutive_npc_rounds < self.config_snapshot().max_consecutive_npc
    }
}

/// 取台词列表末尾 `window` 条，按由旧到新返回。各能力的视图快照共用。
pub(super) fn tail_lines(gs: &GameStatus, window: usize) -> Vec<GameLine> {
    gs.line_list
        .iter()
        .filter(|l| {
            !matches!(l.attribute(), LineAttribute::System)
                && !(matches!(l.attribute(), LineAttribute::Assistant)
                    && l.base.content.trim().is_empty())
        })
        .rev()
        .take(window)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// 一位在场成员（供上帝 Agent 解析角色之间的认知）。
pub(super) struct PeerMember {
    pub role_id: i32,
    pub name: String,
    pub relations: HashMap<i32, String>,
}

/// 角色之间的一条认知：(对方展示名, 文本, 是否来自对方自述)。
pub(super) type PeerNote = (String, String, bool);

/// 该成员对在场其他人的认知（说话者侧优先、对方侧回退；两边都没写则跳过）。
pub(super) fn peer_notes(members: &[PeerMember], self_idx: usize) -> Vec<PeerNote> {
    let mut out = Vec::new();
    let Some(me) = members.get(self_idx) else {
        return out;
    };
    for (idx, other) in members.iter().enumerate() {
        if idx == self_idx {
            continue;
        }
        if let Some(view) = resolve_relation(
            me.role_id,
            other.role_id,
            &me.relations,
            &other.relations,
            None,
        ) {
            let counterparty = matches!(view.source, RelationSource::Counterparty);
            out.push((other.name.clone(), view.text, counterparty));
        }
    }
    out
}
