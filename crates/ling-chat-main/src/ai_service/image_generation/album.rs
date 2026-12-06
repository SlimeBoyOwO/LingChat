//! 全局相册：摄影 Agent 的收藏照片，图片与 album.json 索引存放在 game_data/album。

use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ai_service::tools::atomic_replace;

static INDEX_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlbumCharacter {
    pub folder: String,
    pub name: String,
}

/// 拍摄时的一句台词，供相册回看。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlbumLine {
    pub speaker: String,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlbumPhoto {
    pub id: String,
    pub file: String,
    pub created_at: String,
    /// 照片名，收藏时可自定义，默认取入镜角色名。
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub characters: Vec<AlbumCharacter>,
    #[serde(default)]
    pub scene_name: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub lines: Vec<AlbumLine>,
    /// 图片绝对路径，仅在返回前端时填写。
    #[serde(default, skip_deserializing)]
    pub path: String,
}

fn album_dir() -> PathBuf {
    crate::api::game_data_dir().join("album")
}

fn index_path() -> PathBuf {
    album_dir().join("album.json")
}

fn read_index() -> Result<Vec<AlbumPhoto>> {
    match std::fs::read(index_path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).context("相册索引损坏"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).context("读取相册索引失败"),
    }
}

fn write_index(photos: &[AlbumPhoto]) -> Result<()> {
    let json = serde_json::to_vec_pretty(photos)?;
    atomic_replace(&index_path(), &json).map_err(anyhow::Error::msg)
}

fn with_path(mut photo: AlbumPhoto) -> AlbumPhoto {
    photo.path = album_dir().join(&photo.file).to_string_lossy().into_owned();
    photo
}

/// 按收藏时间倒序列出相册照片。
pub fn list() -> Result<Vec<AlbumPhoto>> {
    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut photos = read_index()?;
    photos.reverse();
    Ok(photos.into_iter().map(with_path).collect())
}

/// 写入一张 PNG 并登记到索引。
pub fn add(
    png: &[u8],
    title: String,
    characters: Vec<AlbumCharacter>,
    scene_name: String,
    prompt: String,
    lines: Vec<AlbumLine>,
) -> Result<AlbumPhoto> {
    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let id = Uuid::new_v4().to_string();
    let file = format!("{id}.png");
    let path = album_dir().join(&file);
    atomic_replace(&path, png).map_err(anyhow::Error::msg)?;
    let photo = AlbumPhoto {
        id,
        file,
        created_at: chrono::Local::now().to_rfc3339(),
        title,
        characters,
        scene_name,
        prompt,
        lines,
        path: String::new(),
    };
    let mut photos = read_index()?;
    photos.push(photo.clone());
    if let Err(e) = write_index(&photos) {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(with_path(photo))
}

pub fn rename(id: &str, title: String) -> Result<()> {
    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut photos = read_index()?;
    let photo = photos
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or_else(|| anyhow::anyhow!("照片不存在"))?;
    photo.title = title;
    write_index(&photos)
}

pub fn delete(id: &str) -> Result<()> {
    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut photos = read_index()?;
    let Some(index) = photos.iter().position(|p| p.id == id) else {
        anyhow::bail!("照片不存在");
    };
    let photo = photos.remove(index);
    write_index(&photos)?;
    let _ = std::fs::remove_file(album_dir().join(&photo.file));
    Ok(())
}
