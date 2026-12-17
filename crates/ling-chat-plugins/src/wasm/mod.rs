//! 插件自带 wasm 组件的运行时入口。
//!
//! 桌面与 Android 走 wasmtime（`inner`）；iOS 禁止 JIT，Cranelift 不可用，整体换成桩
//! （`stub`），对外签名与错误信封保持一致，`host_api::wasm` 那一层不需要门控。

#[cfg(not(target_os = "ios"))]
mod inner;

#[cfg(target_os = "ios")]
mod stub;

#[cfg(not(target_os = "ios"))]
pub(crate) use inner::{call, close, start};

#[cfg(target_os = "ios")]
pub(crate) use stub::{call, close, start};
