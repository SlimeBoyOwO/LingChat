use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static EXEC_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 初始化执行文件目录缓存（必须在 App 启动时调用一次）。
pub fn init_exec_dir() {
    EXEC_DIR
        .set(resolve_exec_dir())
        .expect("执行文件目录已初始化 — 请勿重复调用 init_exec_dir");
}

/// 初始化 data 目录缓存（必须在 App 启动时调用一次）。
pub fn init_data_dir(app: &tauri::AppHandle) {
    DATA_DIR
        .set(resolve_data_dir(app))
        .expect("数据目录已初始化 — 请勿重复调用 init_data_dir");
}

/// 获取已缓存的 data 目录（必须先调用 `init_data_dir`）。
pub fn get_data_dir() -> &'static PathBuf {
    DATA_DIR
        .get()
        .expect("数据目录未初始化 — 请先调用函数 init_data_dir")
}

/// 获取执行文件所在目录（必须先调用 `init_exec_dir`）。
pub fn get_exec_dir() -> &'static Path {
    EXEC_DIR
        .get()
        .expect("执行文件目录未初始化 — 请先调用函数 init_exec_dir")
}

fn resolve_exec_dir() -> PathBuf {
    std::env::current_exe()
        .expect("无法解析获取执行文件路径")
        .parent()
        .expect("执行文件路径不包含父目录")
        .to_path_buf()
}

/// 获取已缓存的 data 目录；没初始化时返回 `None`。
///
/// 给不经过 App 启动流程的调用方（单测、集成测试、外部工具）用。
pub fn try_get_data_dir() -> Option<&'static PathBuf> {
    DATA_DIR.get()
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
            // 旧安装包可能把 Git LFS 指针打进 data.7z；移动端只在首次启动解压，
            // 重新安装不会覆盖已有数据，这里单独修一次音素表。
            repair_bundled_lexicon(app, &data_dir);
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

/// 桌面端播种逻辑。
///
/// - `.official/` 不存在 → 无需操作
/// - `.seeded` 不存在 → 首次启动，全量 seed ← 删除 .official
/// - `.seeded` 存在 + `.official` 存在 → 更新待同步（留给前端 check_resource_sync）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn seed_desktop(
    _app: &tauri::AppHandle,
    data_dir: &std::path::Path,
    seeded: &std::path::Path,
) -> anyhow::Result<()> {
    let official = data_dir.join(".official");

    if !official.exists() {
        return Ok(());
    }

    if !seeded.exists() {
        // 首次启动：全量播种
        tracing::info!("First launch — seeding from .official/");
        crate::resource_sync::sync::seed_full_from_official(data_dir, &official)?;
        std::fs::write(seeded, b"")?;
        std::fs::remove_dir_all(&official)?;
        tracing::info!("Seed complete, .official removed");
    }
    // seeded 存在 + official 存在 → 更新待处理，不自动操作

    Ok(())
}

/// 通过 tauri-plugin-fs 读取打包的 data.7z 并解压到 data_dir。
#[cfg(any(target_os = "android", target_os = "ios"))]
fn seed_via_fs_plugin(app: &tauri::AppHandle, data_dir: &std::path::Path) -> anyhow::Result<()> {
    use anyhow::Context;

    let archive_bytes = read_bundled_archive(app)?;
    let cursor = std::io::Cursor::new(archive_bytes);
    tracing::info!("Extracting data.7z ({} bytes)", cursor.get_ref().len());

    sevenz_rust2::decompress(cursor, data_dir).context("failed to extract data.7z")?;

    tracing::info!("Data extraction from data.7z complete");
    Ok(())
}

/// 读取安装包里的 data.7z。
#[cfg(any(target_os = "android", target_os = "ios"))]
fn read_bundled_archive(app: &tauri::AppHandle) -> anyhow::Result<Vec<u8>> {
    use anyhow::Context;
    use tauri::Manager;
    use tauri_plugin_fs::FsExt;

    let resource_dir = app
        .path()
        .resource_dir()
        .context("failed to resolve resource_dir on mobile")?;
    let base = resource_dir.to_string_lossy();
    let base = base.trim_end_matches('/');
    let archive_asset = format!("{base}/data/data.7z");

    app.fs()
        .read(std::path::Path::new(&archive_asset))
        .with_context(|| format!("failed to read data.7z from {archive_asset}"))
}

/// 旧安装包的 data.7z 里可能只有 Git LFS 指针；从当前安装包单独取出音素表覆盖。
///
/// 只在检测到指针时执行，正常启动没有额外开销；失败仅告警，不阻断启动。
#[cfg(any(target_os = "android", target_os = "ios"))]
fn repair_bundled_lexicon(app: &tauri::AppHandle, data_dir: &std::path::Path) {
    const LFS_POINTER_HEADER: &str = "version https://git-lfs.github.com/spec/v1";

    let rel = crate::ai_service::tts::adapters::sherpa_onnx::ZIPVOICE_LEXICON_REL_PATH;
    let path = data_dir.join(rel);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if !text.starts_with(LFS_POINTER_HEADER) {
        return;
    }

    match extract_bundled_file(app, rel) {
        Ok(bytes) if !bytes.starts_with(LFS_POINTER_HEADER.as_bytes()) => {
            match std::fs::write(&path, bytes) {
                Ok(()) => tracing::info!("已从 data.7z 修复 ZipVoice 音素表: {}", path.display()),
                Err(e) => {
                    tracing::warn!("写入 ZipVoice 音素表失败（{}）: {e}", path.display());
                },
            }
        },
        Ok(_) => tracing::warn!("安装包里的 ZipVoice 音素表仍是 Git LFS 指针，请重新构建安装包"),
        Err(e) => tracing::warn!("从 data.7z 修复 ZipVoice 音素表失败: {e}"),
    }
}

/// 从 data.7z 里取出单个文件。
#[cfg(any(target_os = "android", target_os = "ios"))]
fn extract_bundled_file(app: &tauri::AppHandle, name: &str) -> anyhow::Result<Vec<u8>> {
    use anyhow::Context;

    let bytes = read_bundled_archive(app)?;
    let mut reader = sevenz_rust2::ArchiveReader::new(
        std::io::Cursor::new(bytes),
        sevenz_rust2::Password::empty(),
    )
    .context("打开 data.7z 失败")?;

    let mut found = None;
    reader
        .for_each_entries(|entry, data| {
            if entry.name() == name {
                let mut buf = Vec::new();
                data.read_to_end(&mut buf)?;
                found = Some(buf);
                return Ok(false);
            }
            // 固体压缩必须顺序读完前面的条目；用 sink 避免整块读进内存。
            std::io::copy(data, &mut std::io::sink())?;
            Ok(true)
        })
        .context("遍历 data.7z 失败")?;

    found.with_context(|| format!("data.7z 里没有 {name}"))
}
