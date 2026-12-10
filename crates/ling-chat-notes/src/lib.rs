//! LingChat 语义检索基础。
//!
//! [`embedding`] 提供 ONNX 句向量引擎，供角色记忆召回与 Tool RAG 复用。
//! [`ort_env`] 持有进程唯一的 ONNX Runtime 环境，所有会话构建都从这里取用。

pub mod embedding;
pub mod ort_env;
