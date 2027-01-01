//! 舞台事件：不依赖剧本上下文、由剧本引擎与导演工具共用的事件原语。
//!
//! 每类事件独立存放，新事件直接增加子模块并通过本模块导出。

pub mod ai_dialogue;
pub mod ambient;
pub mod character;
pub mod choice;
pub mod free_dialogue;
pub mod input;
pub mod music;
pub mod narration;
pub mod player;

pub use ai_dialogue::{Dialogue, DialogueOptions};
pub use ambient::{Ambient, emit_ambient};
pub use character::emit_character_action;
pub use choice::{
    ChoiceOutcome, PendingChoice, allows_free_choice_input, cancel_pending_choice,
    emit_choice_cleared, has_pending_choice, present_choice, resolve_choice, resolve_free_choice,
};
pub use free_dialogue::{FreeDialogue, run_free_dialogue};
pub use input::{record_input, wait_for_input};
pub use music::{MusicControl, play_music};
pub use narration::{Narration, narrate};
pub use player::{emit_player_line, player_line};
