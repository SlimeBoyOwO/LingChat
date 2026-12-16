use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static EXEC_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 初始化所有目录缓存（必须在 App 启动时调用一次）。
pub fn init_dir(app: &tauri::AppHandle) {
    EXEC_DIR
        .set(resolve_exec_dir())
        .expect("执行文件目录已初始化 — 请勿重复调用 init_dir");
    DATA_DIR
        .set(resolve_data_dir(app))
        .expect("数据目录已初始化 — 请勿重复调用 init_dir");
}

/// 获取已缓存的 data 目录（必须先调用 `init_dir`）。
pub fn get_data_dir() -> &'static PathBuf {
    DATA_DIR
        .get()
        .expect("数据目录未初始化 — 请先调用函数 init_dir")
}

/// 获取执行文件所在目录（必须先调用 `init_dir`）。
pub fn get_exec_dir() -> &'static Path {
    EXEC_DIR
        .get()
        .expect("执行文件目录未初始化 — 请先调用函数 init_dir")
}

fn resolve_exec_dir() -> PathBuf {
    std::env::current_exe()
        .expect("无法解析获取执行文件路径")
        .parent()
        .expect("执行文件路径不包含父目录")
        .to_path_buf()
}

/// 解析 data 目录路径。
///
/// 优先级：
/// 1. Android：应用专属外部存储 (/storage/emulated/0/Android/data/<package>/files)
/// 2. iOS：沙盒 Documents 目录（配合 Info.ios.plist 的文件共享键，「文件」App 可见）
/// 3. 桌面端开发模式（debug）：项目根目录下的 `data/`
/// 4. 桌面端便携发布：exe 所在目录下的 `data/`（存在时）
/// 5. 桌面端安装发布：各平台应用数据目录
#[cfg(target_os = "android")]
fn resolve_data_dir(app: &tauri::AppHandle) -> PathBuf {
    use tauri_plugin_android_fs::{AndroidFsExt, AppDir};
    app.android_fs()
        .app_storage()
        .resolve_path(None, AppDir::Data)
        .expect("无法解析 Android 外部文件目录")
}

#[cfg(target_os = "ios")]
fn resolve_data_dir(app: &tauri::AppHandle) -> PathBuf {
    use tauri::Manager;
    // 不要改回 app_data_dir()，那部分对「文件」App 不可见
    app.path().document_dir().expect("无法解析 iOS 文档目录")
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn resolve_data_dir(app: &tauri::AppHandle) -> PathBuf {
    if cfg!(debug_assertions) {
        // 桌面端开发模式：项目根目录的 data/
        // 本 crate 位于 <repo>/crates/ling-chat-main，故需上跳两级回仓库根。
        return PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("data");
    }

    // 便携版：exe 旁有 data/ 时直接使用。AppImage 挂载点为只读，排除。
    let appimage = std::env::var_os("APPIMAGE");
    let portable = resolve_exec_dir().join("data");
    if appimage.is_none() && portable.is_dir() {
        return portable;
    }

    // 安装版：Windows %APPDATA%、macOS Application Support、Linux 遵循 XDG
    use tauri::Manager;
    app.path().app_data_dir().expect("无法解析应用数据目录")
}

/// 首次启动时将内嵌资源播种到 data 目录。
///
/// - 移动端（android/ios）：从 APK 中解压 data.7z
/// - 桌面端：从安装包的 `data/.official/` 复制 default 资源
pub fn seed_data_dir(app: &tauri::AppHandle) -> anyhow::Result<()> {
    let data_dir = get_data_dir().clone();
    let seeded = data_dir.join(".seeded");

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let manifest = data_dir.join("data_manifest.json");
        if seeded.exists() && manifest.exists() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&seeded);
        seed_via_fs_plugin(app, &data_dir)?;
        std::fs::write(&seeded, b"")
            .map_err(|e| anyhow::anyhow!("failed to write .seeded marker: {}", e))?;
        tracing::info!("Data directory seeding complete (mobile)");
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        seed_desktop(app, &data_dir, &seeded)?;
    }

    Ok(())
}

/// 定位内嵌默认资源 `.official/` 所在目录。
///
/// 开发版/便携版：位于 data_dir 下；安装版（含 AppImage）：资源被 Tauri 放进
/// 只读的 resource_dir 下，data_dir 里没有，需回退到 resource_dir 读取。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn get_official_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;

    let local = get_data_dir().join(".official");
    if local.exists() {
        return Some(local);
    }

    // 开发版 data/ 已是工作副本，不需要回退；仅安装版需要读只读资源目录
    if cfg!(debug_assertions) {
        return None;
    }

    let bundled = app
        .path()
        .resource_dir()
        .ok()?
        .join("data")
        .join(".official");
    bundled.exists().then_some(bundled)
}

/// 桌面端播种逻辑。
///
/// - `.official/` 不存在 → 无需操作
/// - `.seeded` 不存在 → 首次启动，仅复制缺失文件，不覆盖已有数据、不删除源文件
/// - `.seeded` 存在 + `.official` 存在 → 更新待同步（留给前端 check_resource_sync）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn seed_desktop(
    app: &tauri::AppHandle,
    data_dir: &std::path::Path,
    seeded: &std::path::Path,
) -> anyhow::Result<()> {
    let Some(official) = get_official_dir(app) else {
        return Ok(());
    };

    if !seeded.exists() {
        // 首次启动：全量播种
        tracing::info!("First launch — seeding from {:?}", official);
        crate::resource_sync::sync::seed_full_from_official(data_dir, &official)?;
        std::fs::write(seeded, b"")?;
        tracing::info!("Seed complete");
    }
    // seeded 存在 + official 存在 → 更新待处理，不自动操作

    Ok(())
}

/// 通过 tauri-plugin-fs 读取打包的 data.7z 并解压到 data_dir。
#[cfg(any(target_os = "android", target_os = "ios"))]
fn seed_via_fs_plugin(app: &tauri::AppHandle, data_dir: &std::path::Path) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri::Manager;
    use tauri_plugin_fs::FsExt;

    let resource_dir = app
        .path()
        .resource_dir()
        .context("failed to resolve resource_dir on mobile")?;

    let base = resource_dir.to_string_lossy();
    let base = base.trim_end_matches('/');

    let archive_asset = format!("{}/data/data.7z", base);

    let archive_bytes = app
        .fs()
        .read(std::path::Path::new(&archive_asset))
        .with_context(|| format!("failed to read data.7z from {}", archive_asset))?;

    let cursor = std::io::Cursor::new(archive_bytes);
    tracing::info!("Extracting data.7z ({} bytes)", cursor.get_ref().len());

    sevenz_rust2::decompress(cursor, data_dir).context("failed to extract data.7z")?;

    tracing::info!("Data extraction from data.7z complete");
    Ok(())
}
