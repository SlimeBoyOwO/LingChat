use serde_json::{Value, json};

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::god_agent::capabilities::speaker::SpeakerView;
use crate::db::entities::line::LineAttribute;

use super::model::StoryCandidate;

pub fn capture(gs: &GameStatus) -> Value {
    let view = SpeakerView::capture(gs, 0);
    let start = gs
        .line_list
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, line)| {
            matches!(line.attribute(), LineAttribute::User)
                && crate::ai_service::game_system::auto_save::is_real_dialogue(line)
        })
        .nth(5)
        .map_or(0, |(index, _)| index);
    let recent: Vec<Value> = gs.line_list[start..]
        .iter()
        .filter(|line| {
            !matches!(
                line.attribute(),
                LineAttribute::System | LineAttribute::Tool
            ) && line.base.display_name.as_deref() != Some("系统")
                && !line.content().trim().is_empty()
                && !(matches!(line.attribute(), LineAttribute::Assistant)
                    && line.base.sender_role_id.is_none())
        })
        .map(|line| {
            json!({
                "speaker": line.base.display_name,
                "role_id": line.base.sender_role_id,
                "kind": line.attribute(),
                "text": line.content(),
            })
        })
        .collect();
    let roles: Vec<Value> = view
        .npcs
        .iter()
        .map(|npc| {
            json!({
                "role_id": npc.role_id, "name": npc.name, "persona": npc.info,
                "player_relation": npc.player_relation,
                "player_view": npc.player_view_of_npc,
                "affection": npc.player_affection_tier, "peer_relations": npc.peer_relations,
            })
        })
        .collect();
    let memories: Vec<Value> = view
        .npcs
        .iter()
        .filter_map(|npc| {
            gs.role_manager.get_loaded(npc.role_id).map(|role| {
                json!({
                    "role_id": npc.role_id, "memory": role.memory_bank.data,
                })
            })
        })
        .collect();
    json!({
        "player": view.player_identity_name,
        "current_speaker": gs.current_role_id,
        "scene": gs.current_scene_id, "background": gs.background,
        "music": gs.background_music, "weather": gs.weather_effect,
        "roles": roles, "older_memories": memories, "recent_dialogue": recent,
    })
}

pub fn transition_payload(context: Value, input: &str, candidate: &StoryCandidate) -> Value {
    json!({
        "actual_context": context,
        "latest_user_input": input,
        "opening_requirement": candidate.plan.opening,
        "previous_narrations": candidate.narrations,
        "transition_turns": candidate.transition_turns,
    })
}
