//! 桌面与窗口截图：主动窥屏、截图覆盖层、插件看游戏画面、存档/投屏抓自身窗口共用。
//!
//! 桌面端统一走 xcap（Windows / macOS / Linux X11，Wayland 下部分场景会报错），
//! 移动端保持同名函数并返回 None / Err。

use image::RgbaImage;

/// 抓主显示器整屏并缩到 1024x768 以内返回 JPEG，用于主动窥屏与按窗口抓取失败后的兜底。
pub fn capture_screen_as_jpeg() -> Option<Vec<u8>> {
    let img = grab_desktop_at(None)?;
    encode_jpeg(&img.resize(1024, 768, image::imageops::FilterType::Triangle))
}

/// 抓整屏全分辨率 JPEG，`point` 为 None 时抓主显示器。
/// 截图覆盖层按鼠标所在显示器抓 1:1 像素画面，覆盖层选区依赖精确的像素坐标。
#[cfg(desktop)]
pub fn capture_screen_raw_jpeg_at(point: Option<(i32, i32)>) -> Option<Vec<u8>> {
    encode_jpeg(&grab_desktop_at(point)?)
}

#[cfg(not(desktop))]
pub fn capture_screen_raw_jpeg_at(_point: Option<(i32, i32)>) -> Option<Vec<u8>> {
    None
}

fn encode_jpeg(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let mut jpeg_bytes = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut jpeg_bytes),
        image::ImageFormat::Jpeg,
    )
    .ok()?;
    Some(jpeg_bytes)
}

/// 抓一张「给模型看的画面」：先找标题命中关键词的窗口，找不到就退回整个桌面。
///
/// 插件宿主那条「让角色看一眼玩家的游戏画面」用它。整个桌面（[`capture_screen_as_jpeg`]）
/// 会把 LingChat 自己的窗口、桌面图标一起带上，而这张图是给模型看的，越干净越好，所以
/// 先按窗口抓。
///
/// 三条退路都回整屏（玩家那会儿多半正开着游戏，整屏就是游戏画面）：没找到窗口、
/// 抓取失败、抓回来是一张纯色图（独显全屏的游戏，PrintWindow 常常只给回黑图）。
/// 关键词留空直接抓整屏。
pub fn capture_window_as_jpeg(keyword: &str) -> Option<Vec<u8>> {
    #[cfg(desktop)]
    if let Some(bytes) = capture_named_window(keyword) {
        return Some(bytes);
    }
    #[cfg(not(desktop))]
    let _ = keyword;
    capture_screen_as_jpeg()
}

/// 抓给模型看的那一帧的压缩档位：整屏截图本来就缩到 1024×768，这里对齐同一个量级
/// （约一千 token），够看清搭了什么形状，又不至于把上下文撑起来。
#[cfg(desktop)]
const SHOT_MAX_EDGE: u32 = 1024;
#[cfg(desktop)]
const SHOT_JPEG_QUALITY: u8 = 80;

/// 抓回来的窗口小于这个边长就当作没抓着。窗口最小化（含「最小化后又被枚举到」的
/// 时间差）时，PrintWindow 只能给回标题栏那一小条，甚至几像素——那种图给模型看
/// 只会让它胡说，不如当作抓失败退到整屏。
#[cfg(desktop)]
const SHOT_MIN_EDGE: u32 = 200;

/// 按标题或进程名找窗口并抓图；找不到、抓失败、抓回来的图不像一张画面都给 None
/// （调用方退回整屏）。
#[cfg(desktop)]
fn capture_named_window(keyword: &str) -> Option<Vec<u8>> {
    let key = keyword.trim().to_lowercase();
    if key.is_empty() {
        return None;
    }
    let target = xcap::Window::all()
        .ok()?
        .into_iter()
        .filter(|w| !w.is_minimized().unwrap_or(false))
        .find(|w| {
            w.title()
                .map(|t| t.to_lowercase().contains(&key))
                .unwrap_or(false)
                || w.app_name()
                    .map(|a| a.to_lowercase().contains(&key))
                    .unwrap_or(false)
        })?;
    let img = target.capture_image().ok()?;
    let (w, h) = (img.width(), img.height());
    if w < SHOT_MIN_EDGE || h < SHOT_MIN_EDGE || is_flat(&img) {
        return None;
    }
    crate::utils::image::encode_jpeg_scaled(
        image::DynamicImage::ImageRgba8(img),
        SHOT_MAX_EDGE,
        SHOT_JPEG_QUALITY,
    )
    .ok()
}

/// 整张图是不是一个颜色（稀疏采样，不逐像素）。判掉 PrintWindow 给回的黑图：
/// 真画面里总有几处明暗不同，一整张同色只可能是抓失败。
#[cfg(desktop)]
fn is_flat(img: &RgbaImage) -> bool {
    let (w, h) = img.dimensions();
    let first = img.get_pixel(0, 0).0;
    let (step_x, step_y) = ((w / 16).max(1), (h / 16).max(1));
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            if img.get_pixel(x, y).0 != first {
                return false;
            }
            x += step_x;
        }
        y += step_y;
    }
    true
}

/// 抓本进程自己的窗口（存档缩略图、投屏），按窗口标题精确匹配。
#[cfg(desktop)]
pub fn capture_own_window_by_title(title: &str) -> Result<RgbaImage, String> {
    let pid = std::process::id();
    let target = xcap::Window::all()
        .map_err(|e| format!("枚举窗口失败: {e}"))?
        .into_iter()
        .find(|w| w.pid().ok() == Some(pid) && w.title().map(|t| t == title).unwrap_or(false))
        .ok_or_else(|| format!("未找到窗口: {title}"))?;
    target
        .capture_image()
        .map_err(|e| format!("捕获窗口画面失败: {e}"))
}

#[cfg(not(desktop))]
pub fn capture_own_window_by_title(_title: &str) -> Result<RgbaImage, String> {
    Err("当前平台不支持窗口截图".to_string())
}

/// 抓整屏画面，`point` 为 None 时抓主显示器。
#[cfg(desktop)]
fn grab_desktop_at(point: Option<(i32, i32)>) -> Option<image::DynamicImage> {
    let monitor = pick_monitor(point)?;
    let img = monitor.capture_image().ok()?;
    Some(image::DynamicImage::ImageRgba8(img))
}

#[cfg(not(desktop))]
fn grab_desktop_at(_point: Option<(i32, i32)>) -> Option<image::DynamicImage> {
    None
}

/// 取点所在的显示器，找不到就退回主显示器，再不行取第一块。
#[cfg(desktop)]
fn pick_monitor(point: Option<(i32, i32)>) -> Option<xcap::Monitor> {
    let monitors = xcap::Monitor::all().unwrap_or_default();
    if let Some(point) = point {
        let (x, y) = to_monitor_point(point, &monitors);
        if let Ok(monitor) = xcap::Monitor::from_point(x, y) {
            return Some(monitor);
        }
        if let Some(monitor) = monitors.iter().find(|m| monitor_contains(m, x, y)) {
            return Some(monitor.clone());
        }
    }
    monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())
        .cloned()
}

/// Tauri 的光标坐标是全局物理像素；xcap 只有 Windows 的 from_point 和显示器几何
/// 是物理像素，Linux X11 内部会再乘缩放系数、macOS 是 CG 的逻辑点，按平台换算。
#[cfg(desktop)]
fn to_monitor_point(point: (i32, i32), monitors: &[xcap::Monitor]) -> (i32, i32) {
    #[cfg(target_os = "windows")]
    {
        let _ = monitors;
        point
    }
    #[cfg(not(target_os = "windows"))]
    {
        let scale = monitors
            .iter()
            .find(|m| m.is_primary().unwrap_or(false))
            .or_else(|| monitors.first())
            .and_then(|m| m.scale_factor().ok())
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0);
        (
            (point.0 as f32 / scale) as i32,
            (point.1 as f32 / scale) as i32,
        )
    }
}

#[cfg(desktop)]
fn monitor_contains(monitor: &xcap::Monitor, x: i32, y: i32) -> bool {
    let (Ok(mx), Ok(my), Ok(w), Ok(h)) =
        (monitor.x(), monitor.y(), monitor.width(), monitor.height())
    else {
        return false;
    };
    x >= mx && x < mx + w as i32 && y >= my && y < my + h as i32
}
