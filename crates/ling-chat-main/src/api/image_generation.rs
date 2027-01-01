use crate::ai_service::image_generation::album::{self, AlbumPhoto};
use crate::ai_service::image_generation::{
    self, GenerateImageRequest, GeneratedImage, ImageGenerationSettings, ImageModelCatalog,
    ImageParameters, ImageProviderInfo,
};
use image_generation::profiles::{self, ImageProfiles, ProfileChange};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Serialize)]
pub struct ImageProviderSettings {
    library: ImageProfiles,
    providers: Vec<ImageProviderInfo>,
    defaults: ImageGenerationSettings,
}

#[tauri::command]
pub fn get_image_provider_settings(app: AppHandle) -> ImageProviderSettings {
    ImageProviderSettings {
        library: profiles::load(&app),
        providers: image_generation::list_providers(),
        defaults: ImageGenerationSettings::default(),
    }
}

#[tauri::command]
pub fn update_image_provider_settings(
    app: AppHandle,
    change: ProfileChange,
) -> Result<ImageProfiles, String> {
    let library = profiles::update(&app, change).map_err(|e| e.to_string())?;
    let _ = app.emit("image-generation:settings-changed", ());
    if library.active().is_some() {
        crate::achievements::spawn_unlock(&app, "image_model_ready");
    }
    Ok(library)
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
    parameters: Option<ImageParameters>,
) -> Result<GeneratedImage, String> {
    image_generation::generate(&app, request, expected_profile_id.as_deref(), parameters)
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
