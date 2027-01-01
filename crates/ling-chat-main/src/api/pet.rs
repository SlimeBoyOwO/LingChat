use serde::{Deserialize, Serialize};
#[cfg(desktop)]
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Emitter;
#[cfg(desktop)]
use tauri::LogicalSize;
#[cfg(desktop)]
use tauri::Manager;

// 桌宠点击穿透命中区（桌面端专属，移动端仅作为命令参数反序列化、不读取）。
#[cfg_attr(not(desktop), allow(dead_code))]
#[derive(Clone, Deserialize, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 当前显示器工作区，已按与鼠标位置**完全相同**的公式换算成窗口相对逻辑像素。
///
/// 桌宠前端用它算视线衰减的参考距离（锚点沿鼠标方向到屏幕边缘有多远），所以
/// 必须与 x/y 同坐标系、同 scale_factor。前端自己读 window.screenX/availLeft 不行：
/// 混合 DPI 多显示器下 Chromium 会混用设备像素与 CSS 像素，而这是两个数的比值，
/// 分子分母必须同源误差才会相消。
#[cfg_attr(not(desktop), allow(dead_code))]
#[derive(Clone, Debug, Serialize)]
pub struct ScreenBox {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// 桌宠窗口内的鼠标位置（逻辑/CSS 像素），由 Rust 侧全局轮询循环计算并广播给前端。
/// 坐标系与 DOM 的 clientX/clientY 一致（窗口非装饰时即 webview 视口坐标）。
#[cfg_attr(not(desktop), allow(dead_code))]
#[derive(Clone, Debug, Serialize)]
pub struct CursorPosition {
    pub x: f64,
    pub y: f64,
    /// 取不到显示器信息时为 None，前端据此退回径向参考距离
    pub screen: Option<ScreenBox>,
}

pub struct HitTestState {
    pub solid_rects: Arc<Mutex<Vec<Rect>>>,
    pub enabled: Arc<Mutex<bool>>,
}

impl Default for HitTestState {
    fn default() -> Self {
        Self {
            solid_rects: Arc::new(Mutex::new(Vec::new())),
            enabled: Arc::new(Mutex::new(false)),
        }
    }
}

/// 主窗口上报的桌宠投影镜像（台词/状态/角色），存储并经 `pet:mirror` 广播；
/// 桌宠窗打开（或复用再显示）时用 `pet_get_mirror` 读取播种。
pub struct PetMirrorState(pub Mutex<Option<serde_json::Value>>);

impl Default for PetMirrorState {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

#[tauri::command]
pub fn update_solid_regions(rects: Vec<Rect>, state: tauri::State<'_, HitTestState>) {
    if let Ok(mut locked) = state.solid_rects.lock() {
        *locked = rects;
    }
}

/// 按 label 重申窗口置顶（Windows），其他桌面平台由创建时的 always_on_top 兜底
#[cfg(target_os = "windows")]
fn raise_window(app: &AppHandle, label: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };

    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let raw = HWND(hwnd.0 as *mut core::ffi::c_void);
    unsafe {
        let _ = SetWindowPos(
            raw,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

#[cfg(all(desktop, not(target_os = "windows")))]
fn raise_window(_app: &AppHandle, _label: &str) {}

/// 桌宠点击穿透轮询：全局轮询鼠标位置，只有落在前端上报的 solid 区域内才接收鼠标事件，
/// 其余透明区域把点击让给底下的窗口。同时承担 pet:cursor 鼠标广播，驱动 Live2D 视线与悬停按钮。
/// 桌宠窗首次创建时启动一次，窗口退出桌宠时只是隐藏不销毁，轮询靠 enabled 标志挂起。
#[cfg(desktop)]
pub fn spawn_hit_test_poll(window: tauri::WebviewWindow) {
    static HIT_TEST_SPAWNED: OnceLock<()> = OnceLock::new();
    if HIT_TEST_SPAWNED.set(()).is_err() {
        return;
    }

    let hit_test_state = window.state::<HitTestState>();
    let rects_arc = hit_test_state.solid_rects.clone();
    let enabled_arc = hit_test_state.enabled.clone();
    let app = window.app_handle().clone();

    tauri::async_runtime::spawn(async move {
        let mut was_ignored = false;
        // 上一次向前端广播的鼠标位置：挂机时鼠标不动，若仍 20Hz 无条件
        // emit，webview 渲染进程会被 IPC 持续唤醒而无法进入空闲。
        // 只有位移超过 1 逻辑像素（过滤亚像素抖动）才真正广播。
        let mut last_emitted: Option<(f64, f64)> = None;
        // 上一次广播的工作区矩形。原生拖拽窗口时窗口跟着光标走，窗口相对坐标几乎
        // 不变，只看鼠标位移会漏掉「参考系变了」，所以它也要参与判重。
        let mut last_screen: Option<(f64, f64, f64, f64)> = None;
        // 周期性重申置顶：20Hz 轮询里每 ~2s 一次
        let mut ticks: u32 = 0;
        loop {
            tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

            let enabled = match enabled_arc.lock() {
                Ok(locked) => *locked,
                _ => false,
            };

            if !enabled {
                if was_ignored {
                    let _ = window.set_ignore_cursor_events(false);
                    was_ignored = false;
                }
                continue;
            }

            // 每 ~2s 重申一次桌宠窗与设置窗置顶：别的窗口抢焦点后它们会掉到后面去
            ticks = ticks.wrapping_add(1);
            if ticks.is_multiple_of(40) {
                raise_window(&app, "pet");
                if let Some(settings) = app.get_webview_window("settings")
                    && settings.is_visible().unwrap_or(false)
                {
                    raise_window(&app, "settings");
                }
            }

            // 桌面全局坐标（物理像素），与 outer_position() 同一坐标系
            let Ok(cursor) = window.cursor_position() else {
                continue;
            };

            if let Ok(window_pos) = window.outer_position()
                && let Ok(scale_factor) = window.scale_factor()
            {
                let mouse_x = cursor.x - f64::from(window_pos.x);
                let mouse_y = cursor.y - f64::from(window_pos.y);

                let logical_x = mouse_x / scale_factor;
                let logical_y = mouse_y / scale_factor;

                // 当前显示器工作区，换算方式与鼠标位置逐字一致，
                // 保证两者是同一帧的原子快照。
                let screen = window.current_monitor().ok().flatten().map(|monitor| {
                    let area = monitor.work_area();
                    ScreenBox {
                        left: (f64::from(area.position.x) - f64::from(window_pos.x)) / scale_factor,
                        top: (f64::from(area.position.y) - f64::from(window_pos.y)) / scale_factor,
                        width: f64::from(area.size.width) / scale_factor,
                        height: f64::from(area.size.height) / scale_factor,
                    }
                });

                // 向桌宠前端广播全局鼠标位置
                let moved = match last_emitted {
                    Some((lx, ly)) => {
                        (logical_x - lx).abs() >= 1.0 || (logical_y - ly).abs() >= 1.0
                    },
                    None => true,
                };
                let screen_key = screen
                    .as_ref()
                    .map(|area| (area.left, area.top, area.width, area.height));
                if moved || screen_key != last_screen {
                    let _ = window.emit(
                        "pet:cursor",
                        CursorPosition {
                            x: logical_x,
                            y: logical_y,
                            screen,
                        },
                    );
                    last_emitted = Some((logical_x, logical_y));
                    last_screen = screen_key;
                }

                let mut is_over_solid = false;
                if let Ok(rects) = rects_arc.lock() {
                    for r in rects.iter() {
                        if logical_x >= r.x
                            && logical_y >= r.y
                            && logical_x <= (r.x + r.width)
                            && logical_y <= (r.y + r.height)
                        {
                            is_over_solid = true;
                            break;
                        }
                    }
                }

                if is_over_solid {
                    if was_ignored {
                        let _ = window.set_ignore_cursor_events(false);
                        was_ignored = false;
                    }
                } else {
                    if !was_ignored {
                        let _ = window.set_ignore_cursor_events(true);
                        was_ignored = true;
                    }
                }
            }
        }
    });
}

// ═══════════════════════════ 桌宠窗几何 ═══════════════════════════

/// 桌宠窗宽度基准：头像圆框 210 + 两侧各 27 的呼吸边
#[cfg(desktop)]
const WINDOW_W: f64 = 264.0;
/// 顶部留白：给头像圆框外圈的频谱圆环腾地方，头像带因此整体下移一段
#[cfg(desktop)]
const PET_TOP_PAD: f64 = 26.0;
/// 头像带高度，与前端 components/pet/constants.ts 的 AVATAR_BAND_BASE 同步
#[cfg(desktop)]
const AVATAR_BAND: f64 = 210.0;
/// 输入带预留高度，与前端 CHAT_BAND_MIN_H_BASE 同步。空闲态常驻这一段，
/// 让鼠标在桌宠下方悬停也能召唤输入框
#[cfg(desktop)]
const PET_CHAT_BAND: f64 = 88.0;
/// 空闲态窗高 = 顶部留白 + 头像带 + 输入带预留（台词超出预留带的部分按内容追加）
#[cfg(desktop)]
const PET_IDLE_H: f64 = PET_TOP_PAD + AVATAR_BAND + PET_CHAT_BAND;

/// 设置副窗基准尺寸（逻辑像素），随桌宠缩放整体等比缩放
#[cfg(desktop)]
const SETTINGS_W: f64 = 470.0;
#[cfg(desktop)]
const SETTINGS_H: f64 = 620.0;
/// 设置副窗与桌宠窗的水平间距
#[cfg(desktop)]
const SETTINGS_GAP: f64 = 12.0;

// ═══════════════════════════ 设置副窗 ═══════════════════════════
//
// 设置副窗跟随桌宠移动，可交互：不忽略鼠标事件，
// 尺寸随桌宠缩放整体等比缩放，位置在桌宠左右两侧自适应。

/// 按桌宠位置把设置副窗摆到左右两侧中空间更宽的一侧，并夹取在工作区内。
#[cfg(desktop)]
fn place_pet_settings(app: &AppHandle, pet: &tauri::WebviewWindow) {
    let Some(settings) = app.get_webview_window("settings") else {
        return;
    };
    if !settings.is_visible().unwrap_or(false) {
        return;
    }
    let (Ok(pos), Ok(scale), Ok(pet_size)) =
        (pet.outer_position(), pet.scale_factor(), pet.outer_size())
    else {
        return;
    };
    let Ok(monitor) = pet.current_monitor() else {
        return;
    };
    let Some(monitor) = monitor else {
        return;
    };
    let wa = monitor.work_area();
    let wa_left = f64::from(wa.position.x) / scale;
    let wa_top = f64::from(wa.position.y) / scale;
    let wa_right = wa_left + f64::from(wa.size.width) / scale;
    let wa_bottom = wa_top + f64::from(wa.size.height) / scale;

    let pet_left = f64::from(pos.x) / scale;
    let pet_top = f64::from(pos.y) / scale;
    let pet_w = f64::from(pet_size.width) / scale;

    let size = settings.outer_size().unwrap_or_default();
    let win_w = if size.width > 0 {
        f64::from(size.width) / scale
    } else {
        SETTINGS_W
    };
    let win_h = if size.height > 0 {
        f64::from(size.height) / scale
    } else {
        SETTINGS_H
    };

    let room_left = pet_left - SETTINGS_GAP - wa_left;
    let room_right = wa_right - (pet_left + pet_w + SETTINGS_GAP);
    let (mut x, fits) = if room_left >= room_right && room_left >= win_w {
        (pet_left - win_w - SETTINGS_GAP, true)
    } else if room_right >= win_w {
        (pet_left + pet_w + SETTINGS_GAP, true)
    } else if room_left >= win_w {
        (pet_left - win_w - SETTINGS_GAP, true)
    } else if room_left >= room_right {
        (pet_left - win_w - SETTINGS_GAP, false)
    } else {
        (pet_left + pet_w + SETTINGS_GAP, false)
    };

    let mut y = pet_top + PET_TOP_PAD;
    if !fits {
        // 极端窄屏放不下整窗，靠工作区夹取兜底
        x = x.clamp(wa_left, (wa_right - win_w).max(wa_left));
    }
    y = y.clamp(wa_top, (wa_bottom - win_h).max(wa_top));
    let _ = settings.set_position(tauri::LogicalPosition::new(x, y));
}

#[cfg(not(desktop))]
fn place_pet_settings(_app: &AppHandle, _pet: &tauri::WebviewWindow) {}

/// 打开（或重新显示）设置副窗，尺寸按桌宠缩放等比缩放并立即摆位。
/// 已存在时只改尺寸不重建，保留 webview 内的页签与输入状态。
#[tauri::command]
#[cfg_attr(not(desktop), allow(unused_variables))]
pub async fn open_pet_settings(scale: f64, app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri::{WebviewUrl, WebviewWindowBuilder};

        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let width = SETTINGS_W * scale;
        let height = SETTINGS_H * scale;

        let settings = if let Some(settings) = app.get_webview_window("settings") {
            let _ = settings.set_size(LogicalSize::new(width, height));
            settings
        } else {
            // 仍走 /second 路由：设置页依赖主窗口事件监听同步对话历史
            let settings =
                WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("/second".into()))
                    .title("LingChat Settings")
                    .inner_size(width, height)
                    .decorations(false)
                    .transparent(true)
                    .shadow(false)
                    .resizable(false)
                    .maximizable(false)
                    .minimizable(false)
                    .skip_taskbar(true)
                    .always_on_top(true)
                    .visible(false)
                    .build()
                    .map_err(|e| e.to_string())?;
            tracing::info!("设置副窗已创建");
            settings
        };

        // 先显示再摆位：place_pet_settings 会跳过不可见窗口
        settings.show().map_err(|e| e.to_string())?;
        if let Some(pet) = app.get_webview_window("pet") {
            place_pet_settings(&app, &pet);
        }
        let _ = settings.set_focus();
        raise_window(&app, "settings");
    }
    Ok(())
}

/// 关闭设置副窗：销毁窗口，下次打开重建。
#[tauri::command]
#[cfg_attr(not(desktop), allow(unused_variables))]
pub async fn close_pet_settings(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    if let Some(settings) = app.get_webview_window("settings") {
        let _ = settings.close();
    }
    Ok(())
}

/// 桌宠窗的跟随监听只挂一次：移动时重排设置副窗，重获焦点时重申置顶。
#[cfg(desktop)]
fn watch_pet_window(app: &AppHandle) {
    static PET_WINDOW_WATCHED: OnceLock<()> = OnceLock::new();

    PET_WINDOW_WATCHED.get_or_init(|| {
        let Some(pet) = app.get_webview_window("pet") else {
            return;
        };
        let handle = app.clone();
        pet.on_window_event(move |event| match event {
            tauri::WindowEvent::Focused(true) => {
                raise_window(&handle, "pet");
                raise_window(&handle, "settings");
            },
            tauri::WindowEvent::Moved(_) => {
                if let Some(pet) = handle.get_webview_window("pet") {
                    place_pet_settings(&handle, &pet);
                }
            },
            _ => {},
        });
    });
}

/// 确保桌宠窗存在。已存在时只改宽度不重建（保留 Live2D 模型与输入草稿），
/// 首次创建时落在主窗口左上角并夹取到工作区内。
#[cfg(desktop)]
fn ensure_pet_window(app: &AppHandle, scale: f64) -> tauri::Result<tauri::WebviewWindow> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    if let Some(pet) = app.get_webview_window("pet") {
        let height = pet
            .outer_size()
            .ok()
            .and_then(|size| pet.scale_factor().ok().map(|s| f64::from(size.height) / s))
            .unwrap_or(PET_IDLE_H);
        let _ = pet.set_size(LogicalSize::new(WINDOW_W * scale, height));
        return Ok(pet);
    }

    let pet =
        WebviewWindowBuilder::new(app, "pet", WebviewUrl::App("index.html?window=pet".into()))
            .title("LingChat Pet")
            .inner_size(WINDOW_W * scale, PET_IDLE_H * scale)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .build()?;

    // 首次进入跟随主窗口位置：取主窗左上角，夹取到工作区内保证空闲态完整可见
    if let Some(main) = app.get_webview_window("main")
        && let (Ok(pos), Ok(scale_factor), Ok(monitor)) = (
            main.outer_position(),
            main.scale_factor(),
            main.current_monitor(),
        )
        && let Some(monitor) = monitor
    {
        let wa = monitor.work_area();
        let pet_w = WINDOW_W * scale * scale_factor;
        let pet_h = PET_IDLE_H * scale * scale_factor;
        let x = (pos.x as f64).clamp(
            f64::from(wa.position.x),
            (f64::from(wa.position.x + wa.size.width as i32) - pet_w).max(f64::from(wa.position.x)),
        );
        let y = (pos.y as f64).clamp(
            f64::from(wa.position.y),
            (f64::from(wa.position.y + wa.size.height as i32) - pet_h)
                .max(f64::from(wa.position.y)),
        );
        let _ = pet.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    }

    tracing::info!("桌宠窗已创建");
    Ok(pet)
}

/// 退出全屏，并等到它真正结束。
#[cfg(desktop)]
async fn leave_fullscreen(window: &tauri::WebviewWindow) {
    if !window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let _ = window.set_fullscreen(false);

    // macOS 退出全屏带动画，动画期间 is_fullscreen() 仍然是 true，
    // 这时改窗口一样会被丢掉，所以要等到状态真的翻过来。
    // 超时就继续往下走：降级成修复前的行为，总好过让桌宠模式进不去。
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if !window.is_fullscreen().unwrap_or(false) {
            return;
        }
    }
}

/// 进入桌宠模式：创建/复用桌宠窗并显示，主窗口隐藏冻结（几何与装饰不变）。
/// 主窗口仍是事件队列与对话状态机的权威，台词经 pet_emit_mirror 投影给桌宠窗。
#[tauri::command]
#[cfg_attr(not(desktop), allow(unused_variables))]
pub async fn enter_pet_mode(
    scale: Option<f64>,
    app_handle: AppHandle,
    state: tauri::State<'_, HitTestState>,
) -> Result<(), String> {
    #[cfg(desktop)]
    {
        let scale_val = scale.unwrap_or(1.0);
        let scale_val = if scale_val.is_finite() && scale_val > 0.0 {
            scale_val
        } else {
            1.0
        };

        if let Some(main) = app_handle.get_webview_window("main") {
            // 防 issue #618 的复现路径：F11 全屏 → 进桌宠 → 退出，边框消失
            leave_fullscreen(&main).await;
        }

        let pet = ensure_pet_window(&app_handle, scale_val).map_err(|e| e.to_string())?;
        pet.show().map_err(|e| e.to_string())?;
        let _ = pet.set_focus();
        // 复用再显示时 webview 不会重新挂载，通知前端归零本地状态并重新播种镜像
        let _ = pet.emit("pet:shown", ());

        if let Some(main) = app_handle.get_webview_window("main") {
            let _ = main.hide();
        }

        if let Ok(mut enabled) = state.enabled.lock() {
            *enabled = true;
        }
        spawn_hit_test_poll(pet);
        watch_pet_window(&app_handle);
        tracing::info!("[Pet] 进入桌宠模式：主窗口隐藏，投影窗显示");
    }
    Ok(())
}

/// 退出桌宠模式：桌宠窗隐藏保留（下次进入复用），主窗口恢复显示。
/// 主窗口从未被变形，无需恢复几何。
#[tauri::command]
#[cfg_attr(not(desktop), allow(unused_variables))]
pub async fn exit_pet_mode(
    app_handle: AppHandle,
    state: tauri::State<'_, HitTestState>,
) -> Result<(), String> {
    #[cfg(desktop)]
    {
        if let Ok(mut enabled) = state.enabled.lock() {
            *enabled = false;
        }
        if let Some(settings) = app_handle.get_webview_window("settings") {
            let _ = settings.close();
        }
        if let Some(pet) = app_handle.get_webview_window("pet") {
            let _ = pet.hide();
        }
        if let Some(main) = app_handle.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
        let _ = app_handle.emit_to("main", "pet:exited", ());
        tracing::info!("[Pet] 退出桌宠模式：投影窗隐藏，主窗口恢复");
    }
    Ok(())
}

/// 桌宠窗高度按内容自适应（前端量好内容高度后上报），顶边锚定不动。
/// 高度夹取在空闲态高度与「工作区底边 - 窗口顶边」之间，贴底时对话框靠内部滚动。
#[tauri::command]
#[cfg_attr(not(desktop), allow(unused_variables))]
pub fn pet_resize(height: f64, app: AppHandle) {
    #[cfg(desktop)]
    {
        let Some(pet) = app.get_webview_window("pet") else {
            return;
        };
        let (Ok(pos), Ok(scale), Ok(size)) =
            (pet.outer_position(), pet.scale_factor(), pet.outer_size())
        else {
            return;
        };
        let width = f64::from(size.width) / scale;
        let mut max_h = f64::MAX;
        if let Ok(Some(monitor)) = pet.current_monitor() {
            let wa = monitor.work_area();
            let wa_bottom = f64::from(wa.position.y + wa.size.height as i32);
            max_h = (wa_bottom - f64::from(pos.y)) / scale;
        }
        let h = height.clamp(PET_IDLE_H, max_h.max(PET_IDLE_H));
        let _ = pet.set_size(LogicalSize::new(width, h));
    }
}

/// 桌宠缩放：桌宠窗改宽度（高度随后由前端按内容重报），设置副窗等比缩放并重排。
#[tauri::command]
#[cfg_attr(not(desktop), allow(unused_variables))]
pub fn set_pet_scale(scale: f64, app: AppHandle) {
    #[cfg(desktop)]
    {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if let Some(pet) = app.get_webview_window("pet") {
            let height = pet
                .outer_size()
                .ok()
                .and_then(|size| pet.scale_factor().ok().map(|s| f64::from(size.height) / s))
                .unwrap_or(PET_IDLE_H);
            let _ = pet.set_size(LogicalSize::new(WINDOW_W * scale, height));
        }
        if let Some(settings) = app.get_webview_window("settings")
            && settings.is_visible().unwrap_or(false)
        {
            let _ = settings.set_size(LogicalSize::new(SETTINGS_W * scale, SETTINGS_H * scale));
            if let Some(pet) = app.get_webview_window("pet") {
                place_pet_settings(&app, &pet);
            }
        }
    }
}

/// 主窗口上报投影镜像：存储并广播给桌宠窗。
#[tauri::command]
pub fn pet_emit_mirror(
    mirror: serde_json::Value,
    app: AppHandle,
    state: tauri::State<'_, PetMirrorState>,
) {
    if let Ok(mut locked) = state.0.lock() {
        *locked = Some(mirror.clone());
    }
    #[cfg(desktop)]
    let _ = app.emit_to("pet", "pet:mirror", mirror);
}

/// 桌宠窗打开（或复用再显示）时读取最近一次镜像播种。
#[tauri::command]
pub fn pet_get_mirror(state: tauri::State<'_, PetMirrorState>) -> Option<serde_json::Value> {
    state.0.lock().ok().and_then(|locked| locked.clone())
}
