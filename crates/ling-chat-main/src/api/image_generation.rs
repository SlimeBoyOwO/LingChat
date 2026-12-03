use crate::AppState;
use crate::ai_service::image_generation::album::{self, AlbumPhoto};
use crate::ai_service::image_generation::{
    self, GenerateImageRequest, GeneratedImage, ImageGenerationSettings, ImageModelCatalog,
    ImageProviderInfo,
};
use image_generation::profiles::{ImageProfiles, ProfileChange};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize)]
pub struct ImageProviderSettings {
    library: ImageProfiles,
    providers: Vec<ImageProviderInfo>,
    defaults: ImageGenerationSettings,
}

#[tauri::command]
pub fn get_image_provider_settings(app: AppHandle) -> ImageProviderSettings {
    ImageProviderSettings {
        library: app
            .state::<AppState>()
            .tool_settings
            .read(|file| file.image_generation.clone()),
        providers: image_generation::list_providers(),
        defaults: ImageGenerationSettings::default(),
    }
}

#[tauri::command]
pub fn update_image_provider_settings(
    app: AppHandle,
    change: ProfileChange,
) -> Result<ImageProfiles, String> {
    let state = app.state::<AppState>();
    state
        .tool_settings
        .update(&super::data_dir(), |file| {
            file.image_generation.change(change)
        })
        .map_err(|e| e.to_string())?;
    let _ = app.emit("image-generation:settings-changed", ());
    Ok(state
        .tool_settings
        .read(|file| file.image_generation.clone()))
}

#[tauri::command]
pub fn list_image_generation_providers() -> Vec<ImageProviderInfo> {
    image_generation::list_providers()
}

#[tauri::command]
pub async fn list_image_generation_models(
    app: AppHandle,
    mut settings: ImageGenerationSettings,
    refresh: bool,
) -> Result<ImageModelCatalog, String> {
    settings.normalize();
    image_generation::list_models(&app, &settings, refresh)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn generate_image(
    app: AppHandle,
    request: GenerateImageRequest,
    expected_profile_id: Option<String>,
) -> Result<GeneratedImage, String> {
    image_generation::generate(&app, request, expected_profile_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn album_list() -> Result<Vec<AlbumPhoto>, String> {
    tauri::async_runtime::spawn_blocking(album::list)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn album_rename(id: String, title: String) -> Result<(), String> {
    let title: String = title.trim().chars().take(64).collect();
    tauri::async_runtime::spawn_blocking(move || album::rename(&id, title))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn album_delete(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || album::delete(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
