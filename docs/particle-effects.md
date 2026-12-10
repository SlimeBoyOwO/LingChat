# 落叶 / 蒲公英 / 彩带粒子特效

三个新的氛围层粒子，都挂在「下落粒子」引擎上（与雪、樱花共用 `hooks/useFallingField.ts`）：
物理参数写在 `config/*.ts`，形态在挂载时预渲染成精灵，引擎逐帧只做绘制。

## 三个特效

| 特效   | key         | 形态                                 | 观感                                                                             |
| ------ | ----------- | ------------------------------------ | -------------------------------------------------------------------------------- |
| 落叶   | `Leaves`    | 叶片，每个色相一张精灵，带叶脉与叶柄 | 落得比樱花快、风更斜，翻面时几乎只剩一条线；饱和度压在 78%，哑光                 |
| 蒲公英 | `Dandelion` | 冠毛种子，每种丝数一张精灵           | 几乎没有重量，一屏要飘半分钟，横向风占主导；用左右摇摆代替连续自转，保持冠毛朝上 |
| 彩带   | `Confetti`  | 波浪飘带，六个色相各一张精灵         | 落得快、翻得急、自转幅度大；配色跨色环，同屏不会是一片同色                       |

## 接入位置

- 注册表 `particles/index.ts`：`PARTICLE_EFFECTS` 各加一项（key / label / i18n），设置页与剧本编辑器的下拉都从这里取值。
- 渲染 `GameBackground.vue`：各加一个 `v-if` 分支，强度依次为 1.5 / 1 / 1.5。
- 组件 `particles/{Leaves,Dandelion,Confetti}.vue`：薄壳，只把画布和调参表交给 `useFallingParticle`。
- 剧本侧 `known_effects.rs`：`KNOWN_EFFECTS` 加上三个 key（可用 `pnpm gen:effects` 生成）。
- 词条：`settings.background.particle.*` 与 `scriptEditor.schema.particle.*`，四种语言都要补。
- 图标 `particles/icons.ts`。

## 调参

物理参数结构见 `types/falling.d.ts`（`FallingPhysics` / `SpriteSpec`）：

| 字段                        | 含义                                                              |
| --------------------------- | ----------------------------------------------------------------- |
| `layers`                    | 每层的占比、深度区间与透明度；深度 z 同时决定尺寸、落速与横摆幅度 |
| `speedAtZ1` / `sizeAtZ1`    | 深度为 1 时的落速（像素每秒）与直径（CSS 像素）                   |
| `wind`                      | 基准风加两条周期互质的正弦阵风                                    |
| `sway`                      | 逐粒正弦横摆                                                      |
| `spin` / `rock`             | 连续自转 / 左右摇摆，二选一（蒲公英用 `rock`）                    |
| `flip`                      | 用横向缩放伪造三维翻面，`minWidth` 避免翻到侧面时整粒消失         |
| `fade`                      | 接近画面底部时淡出                                                |
| `perMegapixel` / `maxCount` | 密度随画布面积缩放，并卡住总数上限                                |

形态 `sprite.kind` 新增三种：`leaf`（色相 + 饱和度 + 两端明度）、`seed`（冠毛丝数 + 颜色）、
`ribbon`（色相 + 饱和度 + 两端明度）；绘制在 `useFallingField.ts` 的 `paintSprites` 里。

## 新增一个下落类粒子的步骤

1. 在 `config/` 加一份调参表（`FallingEffect`）。
2. 形态需要新画法时，在 `types/falling.d.ts` 加一种 `SpriteSpec`，并在 `paintSprites` 里补绘制。
3. 加组件薄壳、注册表项、`GameBackground.vue` 分支、图标与词条，跑 `pnpm gen:effects`。
