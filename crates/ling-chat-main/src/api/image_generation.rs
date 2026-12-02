use crate::AppState;
use crate::ai_service::image_generation::album::{self, AlbumPhoto};
use crate::ai_service::image_generation::{
    self, GenerateImageRequest, GeneratedImage, ImageGenerationSettings, ImageModelCatalog,
    ImageProviderInfo,
};
use tauri::{AppHandle, Manager};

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
pub async fn save_image_generation_settings(
    app: AppHandle,
    mut settings: ImageGenerationSettings,
) -> Result<(), String> {
    settings.normalize();
    let mut tools = app.state::<AppState>().tool_settings.get();
    tools.image_generation = settings;
    super::tool_settings::save_tool_settings(app, tools).await
}

#[tauri::command]
pub async fn generate_image(
    app: AppHandle,
    request: GenerateImageRequest,
) -> Result<GeneratedImage, String> {
    image_generation::generate(&app, request)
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
pub async fn album_delete(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || album::delete(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
