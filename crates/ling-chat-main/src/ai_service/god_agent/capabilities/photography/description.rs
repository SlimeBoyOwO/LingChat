//! 自然语言构图与有序角色立绘。

use anyhow::{Context, Result, ensure};

use super::{PhotoSubject, PhotographySettings};
use crate::ai_service::image_generation::{
    GenerateImageRequest, ImageGenerationSettings, prepare_reference_png,
};

const MAX_REFERENCE_BYTES: usize = 20 * 1024 * 1024;

const PORTRAIT_PROMPT: &str = "以各张立绘作为对应角色的身份、服装和画风参考，保留脸部特征、瞳色、发型发色、身形比例、配饰、服装轮廓与配色，以及角、翅膀、尾巴等辨识特征。沿用原立绘的线条和上色风格，描述明确要求换装时保留角色其余特征。没有参考图的角色按文字描绘。
根据画面描述独立设计身体朝向、动作、表情和取景，以本次指定的姿势与视线为准。动作没有写明时，从场景选择一个自然的瞬间，让人物有可信的重心和支撑，身体朝向、手势与视线呼应正在做的事。安静场景保留细微动作。";

pub(super) async fn prepare(
    settings: &mut ImageGenerationSettings,
    photo: &PhotographySettings,
    description: &str,
    subjects: &[PhotoSubject],
    max_references: usize,
) -> Result<(GenerateImageRequest, String)> {
    let description = description.trim();
    ensure!(!description.is_empty(), "请先构图或填写画面描述");
    let mut request = GenerateImageRequest {
        prompt: description.into(),
        ..Default::default()
    };
    if settings.provider == "codex" {
        photo.codex.apply(settings)?;
        if photo.use_codex_references {
            prepare_references(&mut request, subjects, max_references).await?;
        }
    }
    Ok((request, description.into()))
}

async fn prepare_references(
    request: &mut GenerateImageRequest,
    subjects: &[PhotoSubject],
    max_references: usize,
) -> Result<()> {
    let portraits: Vec<_> = subjects
        .iter()
        .filter_map(|subject| subject.portrait_path().ok().map(|path| (subject, path)))
        .take(max_references)
        .collect();
    if portraits.is_empty() {
        return Ok(());
    }

    let byte_budget = MAX_REFERENCE_BYTES / portraits.len();
    let mut references = Vec::with_capacity(portraits.len());
    let mut assignments = String::new();
    for (index, (subject, path)) in portraits.into_iter().enumerate() {
        let name = &subject.name;
        let bytes = tokio::fs::read(path)
            .await
            .with_context(|| format!("读取 {name} 的参考立绘失败"))?;
        let image = tokio::task::spawn_blocking(move || prepare_reference_png(&bytes, byte_budget))
            .await?
            .with_context(|| format!("处理 {name} 的参考立绘失败"))?;
        references.push(image);
        let number = index + 1;
        assignments.push_str(&format!("参考图 {number} 对应「{name}」。\n"));
    }
    let description = &request.prompt;
    request.prompt = format!("{assignments}\n{PORTRAIT_PROMPT}\n\n画面描述\n{description}");
    request.character_references = references;
    Ok(())
}
