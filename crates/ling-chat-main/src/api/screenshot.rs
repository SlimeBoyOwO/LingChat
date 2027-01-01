//! 用户主动截图功能：全屏捕获 → 覆盖窗口框选 → 裁剪结果回传。

use tauri::{AppHandle, Emitter, Manager};
#[cfg(desktop)]
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[cfg(desktop)]
use crate::utils::screen_capture::capture_screen_raw_jpeg_at;

/// 光标所在显示器在桌面坐标系里的物理像素矩形 (x, y, 宽, 高)，取不到光标或
/// 匹配不到显示器时退回主显示器。
#[cfg(desktop)]
fn overlay_monitor_rect(
    app: &AppHandle,
    cursor: Option<(i32, i32)>,
) -> Option<((i32, i32), (u32, u32))> {
    let rect_of = |m: &tauri::Monitor| {
        let pos = m.position();
        let size = m.size();
        ((pos.x, pos.y), (size.width, size.height))
    };
    let monitors = app.available_monitors().unwrap_or_default();
    if let Some((x, y)) = cursor {
        if let Some(m) = monitors.iter().find(|m| {
            let pos = m.position();
            let size = m.size();
            x >= pos.x
                && x < pos.x + size.width as i32
                && y >= pos.y
                && y < pos.y + size.height as i32
        }) {
            return Some(rect_of(m));
        }
    }
    Some(rect_of(&app.primary_monitor().ok().flatten()?))
}

/// 启动截图流程：捕获鼠标所在显示器 → 存储到临时状态 → 在该显示器上创建覆盖窗口供用户框选。
#[tauri::command]
pub async fn start_screenshot(app: AppHandle) -> Result<(), String> {
    // Android: 移动端没有 GDI 截屏能力,改走"拍照 + 调取相册"流程。
    // 不再抓屏、不再创建覆盖层;而是 emit `screenshot:request-source` 事件,
    // 让前端弹出底部 sheet(拍照 / 相册 / 取消)。
    // 用户选好图后,前端调 confirm_screenshot 把图片 base64 传回来,
    // 走和桌面端同一份数据通道。
    #[cfg(target_os = "android")]
    {
        app.emit("screenshot:request-source", ())
            .map_err(|e| format!("emit screenshot:request-source failed: {}", e))?;
        tracing::info!("[Screenshot] Android picker requested.");
        Ok(())
    }

    #[cfg(desktop)]
    {
        // 如果已有覆盖窗口，先关闭
        if let Some(overlay) = app.get_webview_window("screenshot-overlay") {
            let _ = overlay.close();
        }

        let cursor = app
            .cursor_position()
            .ok()
            .map(|p| (p.x.round() as i32, p.y.round() as i32));

        // 捕获鼠标所在显示器的全分辨率截图并编码为 base64
        let Some(jpeg_bytes) = capture_screen_raw_jpeg_at(cursor) else {
            tracing::error!("[Screenshot] Failed to capture full screen.");
            return Err(
                "屏幕捕获失败（macOS 需授予屏幕录制权限，Linux 需使用 X11 会话）".to_string(),
            );
        };
        let base64 = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, &jpeg_bytes);

        // 存储到临时状态，供覆盖窗口启动后获取
        {
            let state = app.state::<crate::AppState>();
            let mut capture = state.screenshot_capture.lock().await;
            capture.full_capture_base64 = Some(base64);
            capture.overlay_label = Some("screenshot-overlay".to_string());
        }

        // 无边框透明覆盖窗口，定位到截图所在的那块显示器
        let w = WebviewWindowBuilder::new(
            &app,
            "screenshot-overlay",
            WebviewUrl::App("screenshot-overlay.html".into()),
        )
        .title("截图选择")
        .decorations(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .shadow(false)
        .focused(true)
        .visible(false);

        // transparent 仅 Windows 支持
        #[cfg(target_os = "windows")]
        let w = w.transparent(true);

        let overlay = w
            .build()
            .map_err(|e| format!("创建截图覆盖窗口失败: {}", e))?;

        match overlay_monitor_rect(&app, cursor) {
            Some((pos, size)) => {
                let _ = overlay.set_position(tauri::PhysicalPosition::new(pos.0, pos.1));
                let _ = overlay.set_size(tauri::PhysicalSize::new(size.0, size.1));
            },
            None => {
                let _ = overlay.set_fullscreen(true);
            },
        }
        let _ = overlay.show();
        let _ = overlay.set_focus();

        tracing::info!("[Screenshot] Overlay window created, waiting for user selection.");
        Ok(())
    }

    // iOS：xcap 不支持（桌面窗口/显示器截图在 iOS 无意义）。这里不能是空函数体——
    // async fn 若无任何 return 分支会返回 ()，与签名 Result<(), String> 类型不匹配，
    // iOS 构建直接编译失败，这里打桩为「不支持」。
    #[cfg(target_os = "ios")]
    {
        tracing::info!("[Screenshot] Not supported on iOS.");
        Err("iOS 暂不支持屏幕截图".to_string())
    }
}

/// 覆盖窗口调用：获取之前存储的全屏截图 base64。
#[tauri::command]
pub async fn get_overlay_data(app: AppHandle) -> Result<String, String> {
    let state = app.state::<crate::AppState>();
    let capture = state.screenshot_capture.lock().await;
    capture
        .full_capture_base64
        .clone()
        .ok_or_else(|| "没有待处理的截图数据".to_string())
}

/// 覆盖窗口调用：用户确认选区，发送裁剪后的 base64 回主窗口。
#[tauri::command]
pub async fn confirm_screenshot(app: AppHandle, base64_cropped: String) -> Result<(), String> {
    // 验证 base64 数据有效
    let _ = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, &base64_cropped)
        .map_err(|e| format!("截图数据无效: {}", e))?;

    // 发送事件到主窗口
    app.emit(
        "screenshot:captured",
        serde_json::json!({ "base64": base64_cropped }),
    )
    .map_err(|e| format!("发送截图事件失败: {}", e))?;

    // 清理
    cleanup(&app).await;
    tracing::info!("[Screenshot] Captured and sent to main window.");
    Ok(())
}

/// 覆盖窗口调用：用户取消截图。
#[tauri::command]
pub async fn cancel_screenshot(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("screenshot:cancelled", ());
    cleanup(&app).await;
    tracing::info!("[Screenshot] Cancelled by user.");
    Ok(())
}

async fn cleanup(app: &AppHandle) {
    // 关闭覆盖窗口
    if let Some(overlay) = app.get_webview_window("screenshot-overlay") {
        let _ = overlay.close();
    }
    // 清理临时状态
    let state = app.state::<crate::AppState>();
    let mut capture = state.screenshot_capture.lock().await;
    capture.full_capture_base64 = None;
    capture.overlay_label = None;
}
