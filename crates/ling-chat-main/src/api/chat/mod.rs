//! 聊天相关 Tauri 命令。
//!
//! send 负责玩家 / 系统消息的一轮对话流程，attachment 负责附件读取与校验及录音落盘，
//! rollback 负责停止生成、回溯与编辑台词，feed 负责文件投喂与无输入触发回复，
//! voice 为历史台词补生成语音，reply_length 调整回复台词数量档位，debug 处理调试指令。

mod attachment;
mod debug;
mod feed;
mod reply_length;
mod rollback;
mod send;
mod voice;

pub use attachment::*;
pub use feed::*;
pub use reply_length::*;
pub use rollback::*;
pub use send::*;
pub use voice::*;
