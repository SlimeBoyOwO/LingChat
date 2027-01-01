//! 平台适配。
//!
//! 目前只处理 Windows 上的 WebView2 启动参数：它们必须在 WebView2 环境创建
//! （`Builder::build()`）**之前**设置，因此无法走 Tauri 的设置体系，只能在此处
//! 直接读 store 文件并写进程环境变量。本模块原先位于 crate 根（`lib.rs`）。

/// 读取 settings.json 中的布尔开关（仅 Windows）。
///
/// 必须在 WebView2 环境创建（`Builder::build()`）之前调用——此时 `AppHandle` 尚不存在，
/// 只能直接解析 store 文件。store 位于 `%APPDATA%\<identifier>\settings.json`
/// （tauri-plugin-store 的 flat 点号键）。文件缺失、解析失败或键缺失时返回 `default`。
#[cfg(target_os = "windows")]
fn read_bool_setting(identifier: &str, key: &str, default: bool) -> bool {
    use serde_json::Value;

    let Some(appdata) = std::env::var("APPDATA").ok() else {
        return default;
    };
    let path = std::path::Path::new(&appdata)
        .join(identifier)
        .join(ling_chat_main::config::STORE_FILE);

    let Ok(content) = std::fs::read_to_string(path) else {
        return default;
    };
    let Ok(json) = serde_json::from_str::<Value>(&content) else {
        return default;
    };
    json.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// Windows：设置 WebView2 启动参数。
///
/// 通过 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 传入：
/// - 未开启 HDR 模式时 `--force-color-profile=scrgb-linear`，避免 HDR 屏上的二次色彩映射；
/// - 开启「强制独显」时 `--force-high-performance-gpu`，让 GPU 进程优先选择独立显卡；
/// - 禁用后台节流：桌宠模式下主窗口隐藏，Chromium 的背景定时器节流会冻住事件队列推进。
///
/// 必须走进程级环境变量统一注入：窗口级 additionalBrowserArgs 会让主窗与后续子窗的
/// WebView2 环境参数不一致，同用户数据目录下创建第二个环境直接报 ERROR_INVALID_STATE。
///
/// 非 Windows 平台为空实现，以便 `run()` 调用点无需 `#[cfg]`。
#[cfg(target_os = "windows")]
pub fn apply_webview2_browser_args(identifier: &str) {
    use ling_chat_main::config::keys;

    let mut args: Vec<&str> = Vec::new();
    if !read_bool_setting(identifier, keys::HDR_MODE_ENABLED, false) {
        args.push("--force-color-profile=scrgb-linear");
    }
    if read_bool_setting(identifier, keys::FORCE_HIGH_PERFORMANCE_GPU, true) {
        args.push("--force-high-performance-gpu");
    }
    args.push("--disable-background-timer-throttling");
    args.push("--disable-backgrounding-occluded-windows");
    args.push("--disable-renderer-backgrounding");

    // 调用点在 WebView2 创建之前，尚无其它线程读取环境变量。
    unsafe {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", args.join(" "));
    }
}

/// 非 Windows 平台无需设置 WebView2 启动参数。
#[cfg(not(target_os = "windows"))]
pub fn apply_webview2_browser_args(_identifier: &str) {}
