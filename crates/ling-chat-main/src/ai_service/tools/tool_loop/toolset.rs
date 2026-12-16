//! 每轮下发的工具集：权限 → Tool RAG 收窄 → 并入上帝 Agent 推荐 → 工具定义。

use std::collections::HashSet;
use std::sync::Arc;

use crate::ai_service::message_system::generator::GeneratorSource;
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::tools::tool_rag::{
    ToolRag, apply_dynamic_search_description, effective_allowed,
};
use crate::ai_service::types::ToolDefinition;

pub(super) struct RoundTools {
    /// 权限矩阵放行的原始工具集，未经 Tool RAG 收窄。
    pub base_allowed: HashSet<String>,
    /// 本轮作为定义下发的工具集。
    pub allowed: HashSet<String>,
    pub definitions: Vec<ToolDefinition>,
}

pub(super) struct Toolset {
    registry: Arc<ToolRegistry>,
    tool_rag: Arc<ToolRag>,
    source: GeneratorSource,
    rag_on: bool,
    recommended: Vec<String>,
}

impl Toolset {
    pub fn new(
        registry: Arc<ToolRegistry>,
        tool_rag: Arc<ToolRag>,
        source: GeneratorSource,
        rag_on: bool,
        recommended: Vec<String>,
    ) -> Self {
        Self {
            registry,
            tool_rag,
            source,
            rag_on,
            recommended,
        }
    }

    pub fn tool_rag(&self) -> &Arc<ToolRag> {
        &self.tool_rag
    }

    /// 按当前角色计算本轮工具集。
    ///
    /// 角色可能在上一轮工具执行中切换，因此每轮重算权限。Tool RAG 下激活集也随之
    /// 重算：第 N 轮 tool_search 命中的工具写进缓存，第 N+1 轮才作为定义下发。
    /// 上帝 Agent 推荐的工具直接并入，模型不用先检索就能调用；推荐不构成授权，
    /// 权限集之外的名字一律丢掉。
    pub fn resolve(&self, role: Option<&str>) -> RoundTools {
        let base_allowed = self.registry.allowed_tools(self.source, role);
        let mut allowed = effective_allowed(&base_allowed, &self.tool_rag, role, self.rag_on);
        allowed.extend(
            self.recommended
                .iter()
                .filter(|name| base_allowed.contains(*name))
                .cloned(),
        );
        let mut definitions = self.registry.definitions_for_allowed(&allowed);
        if self.rag_on {
            // tool_search 的描述要反映本轮能检索到哪些工具；只给入口不给能力线索，
            // 模型不会想到去检索，只会直接回答做不到。
            let available = self.registry.definitions_for_allowed(&base_allowed);
            apply_dynamic_search_description(&mut definitions, &available);
            log_narrowing(&definitions, &available);
        }
        RoundTools {
            base_allowed,
            allowed,
            definitions,
        }
    }
}

fn log_narrowing(sent: &[ToolDefinition], available: &[ToolDefinition]) {
    // 只在真的开了 debug 时算体积，避免每轮为日志做无谓的序列化。
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    let payload_chars = |list: &[ToolDefinition]| -> usize {
        list.iter()
            .map(|def| {
                def.function.name.len()
                    + def.function.description.len()
                    + def.function.parameters.to_string().len()
            })
            .sum()
    };
    tracing::debug!(
        sent = sent.len(),
        searchable = available.len(),
        sent_chars = payload_chars(sent),
        full_chars = payload_chars(available),
        "Tool RAG 工具集已收窄"
    );
}
