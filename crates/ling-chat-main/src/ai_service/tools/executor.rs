use std::collections::HashSet;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tauri::AppHandle;
use thiserror::Error;

use crate::ai_service::types::ToolDefinition;

use super::registry::ToolRegistry;

/// 单次工具调用的只读运行上下文。
#[derive(Clone, Debug, Default)]
pub struct ToolContext {
    pub allowed_tools: HashSet<String>,
    /// 权限矩阵放行的原始工具集，未经 Tool RAG 收窄。
    ///
    /// `tool_search` 用它界定「能检索到哪些工具」：检索结果永远不出这个集合，
    /// 因此收窄工具集不会带来任何权限提升。
    pub base_allowed: HashSet<String>,
    /// 当前角色名，用作 Tool RAG 激活缓存的键。
    pub role_name: Option<String>,
    /// 用于访问 AppState 共享状态的句柄；无宿主环境时为 `None`。
    pub app: Option<AppHandle>,
    /// 本轮固定的角色与存档范围，也用于共享历史引用预算。
    pub memory_session:
        Option<std::sync::Arc<crate::ai_service::game_system::memory::recall::RecallSession>>,
    /// 调用方的取消令牌，供需要等待用户的工具中断。
    pub cancel: Option<tokio_util::sync::CancellationToken>,
}

impl ToolContext {
    pub fn new(allowed_tools: HashSet<String>) -> Self {
        Self {
            base_allowed: allowed_tools.clone(),
            allowed_tools,
            role_name: None,
            app: None,
            memory_session: None,
            cancel: None,
        }
    }

    /// 覆盖权限集快照（Tool RAG 开启时 `allowed_tools` 会比它更窄）。
    pub fn with_base_allowed(mut self, base_allowed: HashSet<String>) -> Self {
        self.base_allowed = base_allowed;
        self
    }

    /// 绑定当前角色名。
    pub fn with_role_name(mut self, role_name: Option<String>) -> Self {
        self.role_name = role_name;
        self
    }

    /// 绑定 AppHandle，供工具访问 db / ai_service / game_status 等共享状态。
    pub fn with_app(mut self, app: AppHandle) -> Self {
        self.app = Some(app);
        self
    }

    pub fn with_memory_session(
        mut self,
        session: std::sync::Arc<crate::ai_service::game_system::memory::recall::RecallSession>,
    ) -> Self {
        self.memory_session = Some(session);
        self
    }

    pub fn with_cancel(mut self, cancel: tokio_util::sync::CancellationToken) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// 这个工具在当前上下文里能不能执行。
    pub fn allows(&self, name: &str) -> bool {
        self.base_allowed.contains(name) || self.allowed_tools.contains(name)
    }

    /// 取 AppHandle，用于访问 AppState 共享状态。无宿主环境时报错。
    pub fn require_app(&self) -> Result<AppHandle, ToolError> {
        self.app
            .clone()
            .ok_or_else(|| ToolError::Execution("当前调用上下文没有宿主环境（AppHandle）".into()))
    }
}

/// 工具成功执行后返回的 JSON 数据。
pub type ToolResult = Value;

/// 工具定义或执行失败。
#[derive(Debug, Error)]
pub enum ToolError {
    #[error("工具参数无效: {0}")]
    InvalidArguments(String),
    #[error("工具执行失败: {0}")]
    Execution(String),
}

/// 可注册并执行的聊天工具。
#[async_trait]
pub trait Tool: Send + Sync {
    /// 返回提供给 LLM 的工具定义。
    fn definition(&self) -> ToolDefinition;

    /// 自定义执行超时；返回 `None` 时使用执行器默认超时（2 秒）。
    fn timeout_hint(&self) -> Option<Duration> {
        None
    }

    /// 需要等待用户操作的工具不套执行器超时，由取消令牌中断。
    fn waits_for_user(&self) -> bool {
        false
    }

    /// 宽松参数模式：跳过执行器的 JSON object 硬门槛与 Schema 子集校验，改用
    /// `types::parse_tool_args` 归一化（拆嵌套 arguments/params、拆双编码 JSON）后
    /// 交给工具自行容错解析。默认 false；只有需要容忍模型把整数写成 "6"/6.0 的
    /// 工具才覆写为 true。
    fn lenient_arguments(&self) -> bool {
        false
    }

    /// 执行成功后会切换当前对话角色。工具闭环据此改用新角色的上下文继续，
    /// 并放弃本批剩余调用。
    fn switches_role(&self) -> bool {
        false
    }

    /// 结果只对本轮请求有效时返回替换用的占位说明：后续请求、角色切换后的新上下文
    /// 与长期记忆里都只保留这段占位。
    fn transient_result(&self) -> Option<&'static str> {
        None
    }

    /// 使用解析后的 JSON object 参数执行工具。
    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError>;
}

/// 生成类工具单次调用模型的时限，等待玩家输入的时间另计。
pub(crate) const GENERATION_TOOL_TIMEOUT: Duration = Duration::from_secs(180);

/// 统一查找、解析、超时并封装工具执行结果。
pub struct ToolExecutor<'a> {
    registry: &'a ToolRegistry,
    timeout: std::time::Duration,
}

impl<'a> ToolExecutor<'a> {
    /// 使用默认两秒超时创建执行器。
    pub fn new(registry: &'a ToolRegistry) -> Self {
        Self {
            registry,
            timeout: std::time::Duration::from_secs(2),
        }
    }

    /// 执行指定工具，并将可恢复错误编码为稳定 JSON。
    pub async fn execute(&self, name: &str, arguments: &str, context: &ToolContext) -> String {
        if !context.allows(name) {
            return error_result(
                "tool_not_allowed",
                format!("当前角色与场景没有工具 {name} 的权限"),
            );
        }

        let Some(tool) = self.registry.get(name) else {
            return error_result("unknown_tool", format!("未知工具: {name}"));
        };

        let lenient = tool.lenient_arguments();
        let arguments = if lenient {
            // 宽松工具自行容错解析，这里只做归一化，不设 object 硬门槛。
            crate::ai_service::types::parse_tool_args(arguments)
        } else {
            match serde_json::from_str::<Value>(arguments) {
                Ok(Value::Object(values)) => Value::Object(values),
                Ok(_) => return error_result("invalid_arguments", "工具参数必须是 JSON object"),
                Err(error) => {
                    tracing::warn!(tool = name, "工具参数 JSON 解析失败: {error}");
                    return error_result("invalid_json", format!("工具参数不是合法 JSON: {error}"));
                },
            }
        };
        if !lenient {
            let definition = tool.definition();
            if let Err(error) = validate_value(name, &definition.function.parameters, &arguments) {
                return error_result("invalid_arguments", error);
            }
        }

        let timeout = tool.timeout_hint().unwrap_or(self.timeout);
        let outcome = if tool.waits_for_user() {
            Ok(tool.execute(context, arguments).await)
        } else {
            tokio::time::timeout(timeout, tool.execute(context, arguments)).await
        };
        match outcome {
            Ok(Ok(result)) => serde_json::to_string(&result).unwrap_or_else(|error| {
                tracing::error!(tool = name, "工具结果序列化失败: {error}");
                error_result("serialization_error", "工具结果无法序列化")
            }),
            Ok(Err(error)) => {
                tracing::warn!(tool = name, "工具执行失败: {error}");
                error_result("tool_error", error.to_string())
            },
            Err(_) => {
                tracing::warn!(tool = name, "工具执行超时");
                error_result("timeout", "工具执行超时")
            },
        }
    }
}

/// 校验当前工具定义使用到的 JSON Schema 子集。所有内置工具只依赖 object、
/// string、integer、number、boolean、array/items、required 与
/// additionalProperties；在执行器统一校验，避免每个工具各自静默忽略类型错误。
fn validate_value(path: &str, schema: &Value, value: &Value) -> Result<(), String> {
    let Some(expected) = schema.get("type").and_then(Value::as_str) else {
        return Ok(());
    };
    match expected {
        "object" => {
            let object = value
                .as_object()
                .ok_or_else(|| format!("{path} 必须是 object"))?;
            let properties = schema
                .get("properties")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            if let Some(required) = schema.get("required").and_then(Value::as_array) {
                for key in required.iter().filter_map(Value::as_str) {
                    if !object.contains_key(key) {
                        return Err(format!("{path} 缺少必填字段 {key}"));
                    }
                }
            }
            if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false)
                && let Some(key) = object.keys().find(|key| !properties.contains_key(*key))
            {
                return Err(format!("{path} 包含未知字段 {key}"));
            }
            for (key, child) in object {
                if let Some(child_schema) = properties.get(key) {
                    validate_value(&format!("{path}.{key}"), child_schema, child)?;
                }
            }
        },
        "array" => {
            let array = value
                .as_array()
                .ok_or_else(|| format!("{path} 必须是 array"))?;
            if let Some(item_schema) = schema.get("items") {
                for (index, item) in array.iter().enumerate() {
                    validate_value(&format!("{path}[{index}]"), item_schema, item)?;
                }
            }
        },
        "string" if !value.is_string() => return Err(format!("{path} 必须是 string")),
        "integer"
            if !value
                .as_number()
                .is_some_and(|number| number.is_i64() || number.is_u64()) =>
        {
            return Err(format!("{path} 必须是 integer"));
        },
        "number" if !value.is_number() => return Err(format!("{path} 必须是 number")),
        "boolean" if !value.is_boolean() => return Err(format!("{path} 必须是 boolean")),
        _ => {},
    }
    Ok(())
}

/// 判定工具结果是否成功：可恢复错误统一编码为 `"ok": false`，缺省视为成功；
/// 带 `exit_code` 的命令结果以退出码为准，非零即失败。
pub(crate) fn tool_result_ok(result: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(result) else {
        return true;
    };
    value.get("ok").and_then(Value::as_bool).unwrap_or(true)
        && value
            .get("exit_code")
            .and_then(Value::as_i64)
            .is_none_or(|code| code == 0)
}

/// 构造稳定的工具错误 JSON。
fn error_result(code: &str, message: impl Into<String>) -> String {
    serde_json::json!({
        "ok": false,
        "error": {
            "code": code,
            "message": message.into(),
        }
    })
    .to_string()
}
