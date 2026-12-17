//! iOS 桩：Cranelift 需要 JIT，iOS 禁止第三方 JIT，故 wasm 能力在 iOS 上直接拒绝。

pub(crate) fn start(
    _path: &str,
    _timeout_ms: u64,
    _memory_limit_mb: Option<u64>,
) -> Result<u32, String> {
    Err("iOS 上不支持 wasm 组件".to_string())
}

pub(crate) fn call(
    _handle: u32,
    _func: &str,
    _args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    Err("iOS 上不支持 wasm 组件".to_string())
}

pub(crate) fn close(_handle: u32) -> Result<(), String> {
    Err("iOS 上不支持 wasm 组件".to_string())
}
