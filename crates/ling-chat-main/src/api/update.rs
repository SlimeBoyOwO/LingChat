//! 移动端版本检测。
//!
//! tauri updater 只支持桌面三平台，APK/iOS 拿不到更新通知，故移动端走独立链路：
//! 拉取发版时生成的 android-latest.json，与内置版本号比较，仅提示不安装。
//! 清单依次从 GitHub Release 与 ModelScope 镜像取，先成功者为准。

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

const GITHUB_URL: &str =
    "https://github.com/SlimeBoyOwO/LingChat/releases/latest/download/android-latest.json";
const MIRROR_URL: &str = "https://www.modelscope.cn/models/lingchat-research-studio/LingChat-release-mirror/resolve/master/android-latest.json";

/// 远端清单。apk_url 指向魔搭直链，release_url 指向 GitHub Release 页。
#[derive(Debug, Deserialize)]
struct RemoteManifest {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    apk_url: String,
    #[serde(default)]
    release_url: String,
}

/// 返回给前端的检测结果。available 为 false 时其余字段无意义。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileUpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub notes: String,
    pub apk_url: String,
    pub release_url: String,
}

fn build_client() -> Result<reqwest::Client, String> {
    // 必须复用统一 TLS 配置：Android 上 reqwest 默认的 rustls-platform-verifier 会 panic
    let tls_config = crate::utils::tls::build_tls_config()?;
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("LingChat-Updater/1.0")
        .tls_backend_preconfigured(tls_config)
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))
}

async fn fetch_manifest(client: &reqwest::Client, url: &str) -> Result<RemoteManifest, String> {
    let resp = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("请求失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("返回状态 {}", resp.status()));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取响应失败: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("解析清单失败: {e}"))
}

/// 检查是否有新的移动端版本。两端点都失败时报错，由前端静默降级。
#[tauri::command]
pub async fn check_mobile_update(app: AppHandle) -> Result<MobileUpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let client = build_client()?;

    // 顺序即优先级：GitHub 为准，镜像兜底
    let manifest = match fetch_manifest(&client, GITHUB_URL).await {
        Ok(m) => m,
        Err(github_err) => {
            tracing::warn!("GitHub 更新清单获取失败: {github_err}，尝试 ModelScope 镜像");
            fetch_manifest(&client, MIRROR_URL)
                .await
                .map_err(|mirror_err| format!("两个更新源均失败: {mirror_err}"))?
        },
    };

    let available = is_newer(&current, &manifest.version);
    let latest = &manifest.version;
    tracing::info!("移动端版本检测: 当前 {current}, 远端 {latest}, 有更新 {available}");

    Ok(MobileUpdateInfo {
        available,
        current_version: current,
        latest_version: manifest.version,
        notes: manifest.notes,
        apk_url: manifest.apk_url,
        release_url: manifest.release_url,
    })
}

/// 语义化版本比较，任一版本串非法时退化为字符串不等。
fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => !latest.is_empty() && latest != current,
    }
}

fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.').map(|p| p.parse::<u64>().ok());
    match (parts.next()?, parts.next()?, parts.next()?) {
        (Some(major), Some(minor), Some(patch)) => Some((major, minor, patch)),
        _ => None,
    }
}
