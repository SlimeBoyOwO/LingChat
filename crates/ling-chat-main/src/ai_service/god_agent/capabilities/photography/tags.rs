//! 画面和逐角色标签按相同的角色顺序关联立绘。

use anyhow::{Context, Result, ensure};

use super::{PhotoSubject, PhotographySettings, prompt::PhotoTags};
use crate::ai_service::image_generation::{GenerateImageRequest, ImageGenerationSettings};

pub(super) async fn prepare(
    settings: &mut ImageGenerationSettings,
    photo: &PhotographySettings,
    tags: &PhotoTags,
    subjects: &[PhotoSubject],
    max_references: usize,
) -> Result<(GenerateImageRequest, String)> {
    ensure!(!tags.is_empty(), "请先构图或填写 tags");
    let prompted: Vec<_> = tags
        .characters
        .iter()
        .filter(|character| !character.tags.trim().is_empty())
        .collect();
    let mut references = Vec::new();
    if photo.use_references {
        // 参考图按逐角色提示词的顺序排列，未构图的角色排在最后。
        let mut ordered: Vec<_> = subjects.iter().collect();
        ordered.sort_by_key(|subject| {
            prompted
                .iter()
                .position(|character| character.role_id == subject.role_id)
                .unwrap_or(usize::MAX)
        });
        for subject in ordered.into_iter().take(max_references) {
            let path = subject.portrait_path()?;
            let bytes = tokio::fs::read(path)
                .await
                .with_context(|| format!("读取 {} 的立绘失败", subject.name))?;
            references.push(bytes);
        }
    }
    let prefix = photo
        .prefix_tags
        .trim()
        .trim_end_matches([',', '，'])
        .trim_end();
    let scene = tags.scene.trim();
    let prompt = if prefix.is_empty() {
        scene.to_owned()
    } else {
        format!("{prefix}, {scene}")
    };
    settings.novelai.width = photo.width;
    settings.novelai.height = photo.height;
    let album_prompt = tags.describe(&prompt);
    let request = GenerateImageRequest {
        prompt,
        character_prompts: prompted.iter().map(|c| c.tags.trim().to_owned()).collect(),
        character_references: references,
        ..Default::default()
    };
    Ok((request, album_prompt))
}
