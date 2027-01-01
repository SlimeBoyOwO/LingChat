// 桌宠几何预算（CSS px，进桌宠模式整体乘 pet.scale）；窗口尺寸必须与 crates/ling-chat-main/src/api/pet.rs 同步

// 两窗共用宽度：头像圆框 210 + 两侧各 27 的呼吸边（两窗同宽，视觉上是一个整体）
export const WINDOW_WIDTH_BASE = 264;

export const AVATAR_BAND_BASE = 210;

// ─── 频谱圆环（桌宠头像外圈）─────────────────────────────
// 圆环要画在头像圆框外侧，但框外原本只有左右各 27 的呼吸边，上方与窗口顶边齐平、一点余量都没有。
// 因此在窗口顶部加一段留白专供圆环，头像尺寸与外观不变。
// 圆心 = (WINDOW_WIDTH_BASE / 2, PET_SPECTRUM_TOP_PAD_BASE + AVATAR_BAND_BASE / 2)，头像半径 105。
export const PET_SPECTRUM_TOP_PAD_BASE = 26;
// 基准半径：紧贴头像圆框外沿（半径 105），再往里 1px 让圆头柱底与框沿之间不留亮缝
export const PET_SPECTRUM_R0_BASE = 104;
// 单根柱最大长度（受窗口上沿限制：r0 + 这个值须 ≤ 105 + 顶部留白，也 ≤ 窗口半宽 132）
export const PET_SPECTRUM_LEN_BASE = 24;
// 频带数与柱数（一一对应）：铺得比主界面密，绕满一圈
export const PET_SPECTRUM_BARS = 96;
// 柱宽占相邻柱间距的比例：1 = 相邻柱相接，整圈不留缝
export const PET_SPECTRUM_BAR_RATIO = 1;
// 辉光（canvas shadowBlur）：每根柱都要多一遍带模糊的填充，关掉最省
export const PET_SPECTRUM_GLOW_BASE = 0;
// 包络跟随速度：比主界面（上升立刻到位、下落 0.18）慢一档，
// 圆环才是缓缓起伏而不是跟着鼓点一下窜到顶
export const PET_SPECTRUM_SMOOTHING = { rise: 0.25, fall: 0.07 };
// 最外缘：128，须 ≤ 132（窗口半宽）且 ≤ 105 + 顶部留白
const PET_SPECTRUM_OUTER_BASE =
  PET_SPECTRUM_R0_BASE + PET_SPECTRUM_LEN_BASE + PET_SPECTRUM_GLOW_BASE;
// 画布边长：最外缘再各留 3px 余量，居中后 x∈[1,263]、y∈[0,262]，都在窗口内
export const PET_SPECTRUM_CANVAS_BASE = 2 * (PET_SPECTRUM_OUTER_BASE + 3);

// 通知条高度上限（钉在对话框下方，超出按实际内容收缩）
export const NOTIFICATION_MAX_BASE = 72;

// ─── 对话/输入带 ─────────────────────────────
// 内容盒左右内缩：盒宽 = 264 - 2 * 27 = 210，与头像圆框直径对齐
export const CHAT_INSET_BASE = 27;
// 内容盒圆角
export const CHAT_RADIUS_BASE = 16;
// 内容盒最小高度：输入态实测内容高约 76，留出呼吸又不空
export const CHAT_BOX_MIN_H_BASE = 82;
// 内容盒与头像带之间的间隙
export const CHAT_BAND_GAP_BASE = 6;
// 输入带预留高度：空闲态窗口常驻这一段，鼠标悬停在桌宠下方即可召唤输入框。
// 间隙 + 盒最小高，保证输入盒出现时窗口高度不变
export const CHAT_BAND_MIN_H_BASE = CHAT_BOX_MIN_H_BASE + CHAT_BAND_GAP_BASE;

// 空闲态窗高 = 顶部频谱留白 + 头像带 + 输入带预留（pet.rs 的 PET_IDLE_H 同步）
export const PET_IDLE_H_BASE = PET_SPECTRUM_TOP_PAD_BASE + AVATAR_BAND_BASE + CHAT_BAND_MIN_H_BASE;

// 对话框正文可达高度兜底（工作区余量不足时按实际余量收紧，超出在盒内滚动）
export const DIALOG_MAX_BASE = 190;
