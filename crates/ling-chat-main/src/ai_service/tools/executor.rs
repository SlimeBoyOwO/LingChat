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
}

impl ToolContext {
    pub fn new(allowed_tools: HashSet<String>) -> Self {
        Self {
            base_allowed: allowed_tools.clone(),
            allowed_tools,
            role_name: None,
            app: None,
            memory_session: None,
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

    /// 宽松参数模式：跳过执行器的 JSON object 硬门槛与 Schema 子集校验，改用
    /// `types::parse_tool_args` 归一化（拆嵌套 arguments/params、拆双编码 JSON）后
    /// 交给工具自行容错解析。默认 false；只有需要容忍模型把整数写成 "6"/6.0 的
    /// 工具才覆写为 true。
    fn lenient_arguments(&self) -> bool {
        false
    }

    /// 使用解析后的 JSON object 参数执行工具。
    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError>;
}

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
        match tokio::time::timeout(timeout, tool.execute(context, arguments)).await {
            Ok(Ok(result)) => serde_json::to_string(&result).unwrap_or_else(|error| {
                tracing::error!(tool = name, "工具结果序列化失败: {error}");
                error_result("serialization_error", "工具结果无法序列化")
            }),
            Ok(Err(error)) => {
                tracing::warn!(tool = name, "工具执行失败: {error}");
                let code = match error {
                    ToolError::InvalidArguments(_) => "invalid_arguments",
                    ToolError::Execution(_) => "tool_error",
                };
                error_result(code, error.to_string())
            },
            Err(_) => {
                tracing::warn!(tool = name, "工具执行超时");
                error_result("timeout", "工具执行超时")
            },
        }
    }
}

/// 校验工具定义的类型、枚举、嵌套字段和联合事件结构，汇总独立字段错误。
pub(crate) fn validate_value(path: &str, schema: &Value, value: &Value) -> Result<(), String> {
    let expected = schema.get("type").and_then(Value::as_str).unwrap_or("");
    let mut errors = Vec::new();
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
                        errors.push(format!("{path} 缺少必填字段 {key}"));
                    }
                }
            }
            if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
                for key in object.keys().filter(|key| !properties.contains_key(*key)) {
                    errors.push(format!("{path} 包含未知字段 {key}"));
                }
            }
            for (key, child) in object {
                if let Some(child_schema) = properties.get(key).or_else(|| {
                    schema
                        .get("additionalProperties")
                        .filter(|schema| schema.is_object())
                }) {
                    if let Err(error) =
                        validate_value(&format!("{path}.{key}"), child_schema, child)
                    {
                        errors.push(error);
                    }
                }
            }
        },
        "array" => {
            let array = value
                .as_array()
                .ok_or_else(|| format!("{path} 必须是 array"))?;
            if let Some(item_schema) = schema.get("items") {
                for (index, item) in array.iter().enumerate() {
                    if let Err(error) =
                        validate_value(&format!("{path}[{index}]"), item_schema, item)
                    {
                        errors.push(error);
                    }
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
    if let Some(text) = value.as_str() {
        let length = text.chars().count() as u64;
        if let Some(min) = schema.get("minLength").and_then(Value::as_u64)
            && (length < min || (min > 0 && text.trim().is_empty()))
        {
            errors.push(format!("{path} 需要至少 {min} 个字符，不能全为空白"));
        }
        if let Some(max) = schema.get("maxLength").and_then(Value::as_u64)
            && length > max
        {
            errors.push(format!("{path} 最多 {max} 个字符"));
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        errors.push(format!(
            "{path} 必须为以下值之一：{}；收到 {value}",
            Value::Array(options.clone())
        ));
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if let Some(variants) = schema.get("anyOf").and_then(Value::as_array) {
        let mut selected_error = None;
        for variant in variants {
            match validate_value(path, variant, value) {
                Ok(()) => return Ok(()),
                Err(error) => {
                    let matches_type = value.get("type").is_some_and(|kind| {
                        variant
                            .pointer("/properties/type/enum")
                            .and_then(Value::as_array)
                            .is_some_and(|types| types.contains(kind))
                    });
                    if matches_type || selected_error.is_none() {
                        selected_error = Some(error);
                    }
                },
            }
        }
        return Err(selected_error.unwrap_or_else(|| format!("{path} 没有匹配的结构")));
    }
    Ok(())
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
