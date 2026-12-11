//! 摄影的提示词格式和渲染入口。供应商适配器负责准备各自的请求。

use anyhow::{Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};

use super::{GenerateImageRequest, ImageGenerationSettings, PhotographySettings, factory};

const NOVELAI_PROMPT: &str = "你是一个摄影Agent，需要在当前对话场景中，输出 AI Tag 描绘出当前场景的图片，其中：

1. 按行输出，格式固定：第一行以「画面:」开头，写人数（如 1girl, 2girls, 1boy, solo）以及整体的场景、构图、摄影视角、光线与氛围；之后每个入镜角色单独一行，以「角色名:」开头（角色名与入镜角色列表完全一致，按列表顺序输出，列表顺序就是画面中从左到右的站位），写该角色的体型与形态（如 girl, loli, petite, cute）、发型发色、瞳色、服饰、动作、表情和视线。每个角色的外观只依据该角色自己的服装描述与立绘，不得套用其他角色的外观；既没有服装描述也没有立绘的角色不写发色、瞳色与服饰。服饰依据提供的角色服装描述转写成 tag；如果最近对话内容表明角色已经换了衣服、与服装描述不符，以对话内容为准。tag 一律使用英文。没有入镜角色时只输出「画面:」一行，不写人物 tag。
2. 画面行写当前场景的描述，构图，摄影视角，氛围等；人物的动作与表情写在对应的角色行
3. 如果附带了入镜角色的立绘，以立绘确认每个角色的长相（发型、发色、瞳色、服装颜色和种类）。如果附带了当前游戏画面截图，可参考其中的场景与氛围；
   以下是参考（假设入镜角色名为「小雪」）：
画面: 1girl, solo, sitting beneath a blooming cherry tree in a quiet courtyard, portrait composition, cowboy shot from head to ankles, slightly left of center, head in the upper third, the cherry tree above with pale blossoms that spill across the upper frame, loose petals drift down, a low stone wall and weathered bench in background, soft grass and fallen petals cover the ground, diffused spring light, pale pink and cream palette, delicate and still, from side
小雪: girl, petite, cute, white sundress, black and gold straw hat, sitting with knees drawn together, both hands resting in lap, petals on shoulders and lap, looking at viewer, light smile

人物的动作和表情不要参考参考图中的，要符合当前对话内容。参考图仅参考人物服装，此刻的表情（仅供参考，允许根据实际对话内容使用更贴合的表情，表情只用一个词描述，不要太多），和背景氛围。
参考这里的ai tags，描绘其他类似场景的有意思的构图。只按上述格式输出 AI Tag，不要输出任何其他内容。无特殊需求不要用广视角，突出人物主体，如果人物在和主角对话则加个 looking at viewer,
注意，如果你的拍摄角度不包含某些服饰（比如如果只拍脸，上半身之类的）则提示词不要包含拍不到的服饰内容（比如upper body且 standing 则不描述脚部服饰比如鞋子或者袜子。
给出的tags要符合场景且有灵动感，比如在和她一起看星星则场景应该是她在我的旁边近距离拍摄仰望天空。要代入角色，摄影师的视角。作图要符合当前内容，而不是从插画的构图思想出发。
竟可能多用短词而不是句子类型的 tag， 贴合当前聊天内容。";

const CHATGPT_IMAGE_PROMPT: &str = "你是摄影 Agent。为当前对话中的一个瞬间写一段可直接交给 ChatGPT Image 的自然语言画面描述，只输出正文。
先选出符合对话和拍摄要求的一瞬，描述正在发生的动作。写清镜头能看到的身体朝向、重心或支撑点、手和物件或人物怎样接触，以及视线落在哪里。站立时交代承重，坐下或倚靠时交代身体依靠的位置；多人各有自己的动作和视线。动作与表情要符合心情和当时的情境，安静的场面可以只有一次回头或手指轻触。拍摄要求明确指定姿势、表情或看镜头时，以它为准。
按入镜顺序从左到右写清每个人可见的辨识特征。用具体形状和颜色描述立绘里的脸型和瞳色、发型和发色渐变、发饰，以及角、翅膀、尾巴等标志性特征。写清当前服装的轮廓、主辅配色和醒目的饰件。用各自的立绘和服装描述区分人物，缺少依据的特征省略。明确换装时写出新服装，保留角色自身的辨识特征。
选择能看清动作和人物关系的镜头距离、角度和取景，再补充环境和光线。立绘提供外观、比例、线条和上色风格，截图提供场景信息，人物姿势由当前事件和拍摄要求决定。没有入镜角色时只描述场景。画面不出现游戏界面、台词文字或水印。";

const PROMPT_MISMATCH: &str = "请重新构图或填写当前生图供应商所需的提示词";

/// 可入镜的在场角色。
#[derive(Clone, Serialize)]
pub struct PhotoSubject {
    pub role_id: i32,
    pub name: String,
    pub folder: String,
    pub clothes: String,
    /// 角色卡里当前服装的文字描述。
    #[serde(skip)]
    pub outfit: String,
}

impl PhotoSubject {
    pub(crate) fn portrait_path(&self) -> Result<String> {
        crate::api::character::get_avatar_file(
            self.folder.clone(),
            "正常".into(),
            self.clothes.clone(),
        )
        .map_err(|e| anyhow!("找不到 {} 的立绘：{e}", self.name))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PhotoPromptFormat {
    Tags,
    Description,
}

impl PhotoPromptFormat {
    pub(crate) fn instructions(self) -> &'static str {
        match self {
            Self::Tags => NOVELAI_PROMPT,
            Self::Description => CHATGPT_IMAGE_PROMPT,
        }
    }

    pub(crate) fn parse(self, output: String, cast: &[&PhotoSubject]) -> PhotoPrompt {
        match self {
            Self::Tags => PhotoPrompt::Tags(parse_tags(&output, cast)),
            Self::Description => PhotoPrompt::Description {
                description: output,
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum PhotoPrompt {
    Tags(PhotoTags),
    Description { description: String },
}

/// 画面 tags 与逐角色 tags；角色 tags 进 NovelAI 的角色提示词。
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PhotoTags {
    pub scene: String,
    pub characters: Vec<CharacterTags>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CharacterTags {
    pub role_id: i32,
    pub name: String,
    pub tags: String,
}

impl PhotoTags {
    pub(super) fn is_empty(&self) -> bool {
        self.scene.trim().is_empty() && self.characters.iter().all(|c| c.tags.trim().is_empty())
    }

    /// 存进相册的文本：画面一行，每个角色一行。
    pub(super) fn describe(&self, prompt: &str) -> String {
        let mut text = prompt.to_string();
        for c in self.characters.iter().filter(|c| !c.tags.trim().is_empty()) {
            text.push_str(&format!("\n{}: {}", c.name, c.tags.trim()));
        }
        text
    }
}

/// 按「画面: …」「角色名: …」逐行解析；没有行首标记的内容接到上一段，全无标记时整体视为画面。
fn parse_tags(output: &str, cast: &[&PhotoSubject]) -> PhotoTags {
    let mut tags = PhotoTags {
        scene: String::new(),
        characters: cast
            .iter()
            .map(|s| CharacterTags {
                role_id: s.role_id,
                name: s.name.clone(),
                tags: String::new(),
            })
            .collect(),
    };
    let mut current: Option<usize> = None;
    for line in output.lines() {
        let line = line.trim().trim_start_matches(['-', '*']).trim();
        if line.is_empty() {
            continue;
        }
        let split = line
            .split_once([':', '：'])
            .map(|(key, rest)| (key.trim().trim_matches(['「', '」', '*']), rest.trim()));
        let body = match split {
            Some(("画面", rest)) => {
                current = None;
                rest
            },
            Some((key, rest))
                if let Some(i) = tags.characters.iter().position(|c| c.name == key) =>
            {
                current = Some(i);
                rest
            },
            _ => line,
        };
        let target = match current {
            Some(i) => &mut tags.characters[i].tags,
            None => &mut tags.scene,
        };
        if !target.is_empty() && !body.is_empty() {
            target.push_str(", ");
        }
        target.push_str(body);
    }
    tags
}

impl PhotoPrompt {
    pub(super) fn tags(&self) -> Result<&PhotoTags> {
        match self {
            Self::Tags(tags) => Ok(tags),
            Self::Description { .. } => bail!(PROMPT_MISMATCH),
        }
    }
}

pub(super) struct PreparedPhoto {
    pub request: GenerateImageRequest,
    pub album_prompt: String,
    pub timeout_secs: Option<u64>,
}

impl PreparedPhoto {
    pub(super) fn from_description(prompt: &PhotoPrompt) -> Result<Self> {
        let PhotoPrompt::Description { description } = prompt else {
            bail!(PROMPT_MISMATCH);
        };
        let description = description.trim();
        ensure!(!description.is_empty(), "请先构图或填写画面描述");
        Ok(Self {
            request: GenerateImageRequest {
                prompt: description.into(),
                ..Default::default()
            },
            album_prompt: description.into(),
            timeout_secs: None,
        })
    }
}

pub(crate) fn prompt_format(settings: &ImageGenerationSettings) -> Result<PhotoPromptFormat> {
    factory::create_image_provider(settings)?.photography_prompt_format()
}

/// 渲染并返回相册中要保存的提示词。
pub(crate) async fn render_photo(
    settings: &ImageGenerationSettings,
    photo: &PhotographySettings,
    prompt: &PhotoPrompt,
    subjects: &[PhotoSubject],
) -> Result<(Vec<u8>, String)> {
    let mut provider = factory::create_image_provider(settings)?;
    let prepared = provider.prepare_photo(photo, prompt, subjects).await?;
    let (png, _) = super::render_with_provider(
        provider.as_ref(),
        &settings.model,
        prepared.timeout_secs.unwrap_or(settings.timeout_secs),
        &prepared.request,
    )
    .await?;
    Ok((png, prepared.album_prompt))
}
