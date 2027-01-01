<template>
  <div class="pet-letter-hint">
    <!-- 卡片：迷你信纸，从头像右上滑出，几秒后缩成角标 -->
    <Transition name="lh-card">
      <div
        v-if="phase === 'card'"
        :key="`card-${seq}`"
        ref="cardEl"
        class="lh-card"
        :title="t('views.pet.letterHint.dismiss')"
        @click="clearLetterHint"
      >
        <div class="lh-paper">
          <span class="lh-tape" aria-hidden="true"></span>
          <div class="lh-head">
            <svg class="lh-env" viewBox="0 0 40 36" aria-hidden="true">
              <defs>
                <linearGradient id="lhEnvBody" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0" stop-color="#fbe4c0" />
                  <stop offset="1" stop-color="#efc896" />
                </linearGradient>
                <linearGradient id="lhEnvFront" x1="0" y1="0" x2="1" y2="1">
                  <stop offset="0" stop-color="#f9dcad" />
                  <stop offset="1" stop-color="#eabf85" />
                </linearGradient>
                <linearGradient id="lhSeal" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0" stop-color="#f2779c" />
                  <stop offset="1" stop-color="#bd3260" />
                </linearGradient>
              </defs>
              <!-- 掀开的后翻盖 -->
              <path
                d="M4 14.5 20 3.5 36 14.5 20 21.5Z"
                fill="#fdeed4"
                stroke="#e3c496"
                stroke-width="0.9"
                stroke-linejoin="round"
              />
              <!-- 探出来的信纸：三行笔画随呼吸上下浮动 -->
              <g class="lh-env-letter">
                <rect
                  x="11"
                  y="4.5"
                  width="18"
                  height="13"
                  rx="2"
                  fill="#fffdf7"
                  stroke="#e6cfa4"
                  stroke-width="0.9"
                />
                <path
                  d="M14.5 8.5h11M14.5 11.5h7"
                  stroke="#cfa870"
                  stroke-width="1.1"
                  stroke-linecap="round"
                />
              </g>
              <rect x="4" y="14" width="32" height="18.5" rx="3" fill="url(#lhEnvBody)" />
              <path
                d="M4 15.6 20 26l16-10.4V29a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3Z"
                fill="url(#lhEnvFront)"
              />
              <path
                d="M4 15.6 20 26l16-10.4"
                fill="none"
                stroke="#fff"
                stroke-opacity="0.55"
                stroke-width="1.1"
                stroke-linejoin="round"
              />
              <circle cx="20" cy="25.4" r="4.7" fill="url(#lhSeal)" />
              <path
                d="M20 27.9c-1.7-1.2-2.5-2-2.5-2.9a1.4 1.4 0 0 1 2.5-.8 1.4 1.4 0 0 1 2.5.8c0 .9-.8 1.7-2.5 2.9Z"
                fill="#ffdbe8"
                opacity="0.9"
              />
            </svg>
            <div class="lh-copy">
              <div class="lh-title">{{ headline }}</div>
              <div class="lh-meta">{{ meta }}</div>
            </div>
          </div>
          <!-- 字迹：入场时逐行划出来 -->
          <div class="lh-lines" aria-hidden="true"><i></i><i></i><i></i></div>
          <div class="lh-foot">
            <span>{{ t("views.pet.letterHint.openHint") }}</span>
            <ArrowRight :size="11" class="lh-arrow" />
          </div>
        </div>
        <svg class="lh-sparkle lh-sparkle-a" viewBox="0 0 12 12" aria-hidden="true">
          <path :d="SPARK_PATH" fill="#ffd68f" />
        </svg>
        <svg class="lh-sparkle lh-sparkle-b" viewBox="0 0 12 12" aria-hidden="true">
          <path :d="SPARK_PATH" fill="#ffb7cf" />
        </svg>
        <svg class="lh-sparkle lh-sparkle-c" viewBox="0 0 12 12" aria-hidden="true">
          <path :d="SPARK_PATH" fill="#fff3d0" />
        </svg>
      </div>
    </Transition>

    <!-- 未读角标：常驻到用户回主对话看过 / 点掉 -->
    <Transition name="lh-badge">
      <button
        v-if="phase === 'badge'"
        type="button"
        ref="badgeEl"
        class="lh-badge"
        :title="badgeTip"
        :aria-label="badgeTip"
        @click.stop="clearLetterHint"
      >
        <span class="lh-badge-tile">
          <svg viewBox="0 0 24 22" aria-hidden="true">
            <defs>
              <linearGradient id="lhBadgeFront" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stop-color="#f9dcad" />
                <stop offset="1" stop-color="#e8bb80" />
              </linearGradient>
              <linearGradient id="lhBadgeSeal" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0" stop-color="#f2779c" />
                <stop offset="1" stop-color="#bd3260" />
              </linearGradient>
            </defs>
            <rect x="1.5" y="4" width="21" height="15.5" rx="2.6" fill="#f6dcb2" />
            <path
              d="M1.5 5.8 12 13.4l10.5-7.6V17a2.6 2.6 0 0 1-2.6 2.6H4.1A2.6 2.6 0 0 1 1.5 17Z"
              fill="url(#lhBadgeFront)"
            />
            <path
              d="M1.5 5.8 12 13.4l10.5-7.6"
              fill="none"
              stroke="#fff"
              stroke-opacity="0.55"
              stroke-width="1.1"
              stroke-linejoin="round"
            />
            <circle cx="12" cy="13" r="3.4" fill="url(#lhBadgeSeal)" />
            <path
              d="M12 14.8c-1.2-.9-1.8-1.5-1.8-2.1a1 1 0 0 1 1.8-.6 1 1 0 0 1 1.8.6c0 .6-.6 1.2-1.8 2.1Z"
              fill="#ffdbe8"
              opacity="0.9"
            />
          </svg>
          <span class="lh-dot" aria-hidden="true"></span>
        </span>
      </button>
    </Transition>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { ArrowRight } from "@lucide/vue";
import {
  clearLetterHint,
  letterHintPage,
  letterHintPhase,
  letterHintSeq,
  letterHintTitle,
  letterHintTotal,
  letterHintUpdate,
} from "./letterHint";

const SPARK_PATH =
  "M6 0c.7 3.5 2.5 5.3 6 6-3.5.7-5.3 2.5-6 6-.7-3.5-2.5-5.3-6-6 3.5-.7 5.3-2.5 6-6Z";

const { t } = useI18n();

const cardEl = ref<HTMLElement | null>(null);
const badgeEl = ref<HTMLElement | null>(null);

const phase = letterHintPhase;
const seq = letterHintSeq;

const headline = computed(() =>
  t(letterHintUpdate.value ? "views.pet.letterHint.cardUpdate" : "views.pet.letterHint.cardNew"),
);
const meta = computed(() => {
  const page = t("views.pet.letterHint.pageOf", {
    page: letterHintPage.value + 1,
    total: letterHintTotal.value,
  });
  return letterHintTitle.value ? `${page} · ${letterHintTitle.value}` : page;
});
const badgeTip = computed(() =>
  t("views.pet.letterHint.badgeTip", { page: letterHintPage.value + 1 }),
);

/** 点击穿透命中区要跟着可见的那一块走 */
const getBoxRect = () =>
  (phase.value === "card" ? cardEl.value : badgeEl.value)?.getBoundingClientRect() ?? null;

defineExpose({ getBoxRect });
</script>

<style scoped>
.pet-letter-hint {
  --s: var(--pet-ui-scale, 1);
  position: absolute;
  top: calc(22px * var(--s));
  right: calc(4px * var(--s));
  z-index: 50;
  width: 0;
  height: 0;
}

/* ── 卡片 ─────────────────────────────── */
.lh-card {
  position: absolute;
  top: 0;
  right: 0;
  width: calc(164px * var(--s));
  transform-origin: top right;
  cursor: pointer;
}

.lh-paper {
  position: relative;
  padding: calc(10px * var(--s)) calc(10px * var(--s)) calc(8px * var(--s));
  border: 1px solid rgba(176, 145, 100, 0.55);
  border-radius: calc(10px * var(--s));
  background-color: #fdf8ec;
  background-image:
    radial-gradient(120% 80% at 16% 0%, rgba(255, 255, 255, 0.9), rgba(255, 255, 255, 0) 62%),
    repeating-linear-gradient(
      transparent 0,
      transparent calc(15px * var(--s) - 1px),
      rgba(120, 150, 190, 0.14) calc(15px * var(--s) - 1px),
      rgba(120, 150, 190, 0.14) calc(15px * var(--s))
    );
  box-shadow:
    0 calc(10px * var(--s)) calc(22px * var(--s)) rgba(20, 12, 4, 0.42),
    inset 0 1px 0 rgba(255, 255, 255, 0.9);
  transform: rotate(-2.5deg);
  animation: lh-float 3.4s ease-in-out infinite;
}

.lh-tape {
  position: absolute;
  top: calc(-5.5px * var(--s));
  left: 50%;
  width: calc(42px * var(--s));
  height: calc(11px * var(--s));
  border-radius: calc(2px * var(--s));
  background-image: repeating-linear-gradient(
    45deg,
    rgba(250, 205, 110, 0.9) 0 5px,
    rgba(255, 246, 216, 0.9) 5px 10px
  );
  box-shadow: 0 calc(1px * var(--s)) calc(3px * var(--s)) rgba(40, 25, 5, 0.3);
  transform: translateX(-50%) rotate(-4deg);
}

.lh-head {
  display: flex;
  align-items: flex-start;
  gap: calc(7px * var(--s));
}

.lh-env {
  flex: none;
  width: calc(31px * var(--s));
  height: calc(28px * var(--s));
  margin-top: calc(-1px * var(--s));
  filter: drop-shadow(0 calc(2px * var(--s)) calc(3px * var(--s)) rgba(90, 60, 20, 0.28));
}

.lh-env-letter {
  animation: lh-peek 3s ease-in-out infinite;
}

.lh-copy {
  min-width: 0;
  flex: 1;
}

.lh-title {
  font-size: calc(11.5px * var(--s));
  font-weight: 600;
  line-height: 1.3;
  letter-spacing: 0.2px;
  color: #3b3226;
}

.lh-meta {
  margin-top: calc(2px * var(--s));
  font-size: calc(9.5px * var(--s));
  line-height: 1.3;
  color: #796b57;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.lh-lines {
  display: flex;
  flex-direction: column;
  gap: calc(4px * var(--s));
  margin-top: calc(8px * var(--s));
}

.lh-lines i {
  height: calc(2.5px * var(--s));
  border-radius: 999px;
  background-color: rgba(121, 107, 87, 0.26);
  transform-origin: left center;
  animation: lh-write 0.5s ease-out both;
}

.lh-lines i:nth-child(1) {
  width: 100%;
  animation-delay: 0.22s;
}

.lh-lines i:nth-child(2) {
  width: 84%;
  animation-delay: 0.38s;
}

.lh-lines i:nth-child(3) {
  width: 58%;
  animation-delay: 0.54s;
}

.lh-foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: calc(3px * var(--s));
  margin-top: calc(7px * var(--s));
  font-size: calc(9.5px * var(--s));
  font-weight: 600;
  color: #b5562f;
}

.lh-arrow {
  transition: transform 0.2s ease-out;
}

.lh-card:hover .lh-arrow {
  transform: translateX(calc(2px * var(--s)));
}

.lh-sparkle {
  position: absolute;
  width: calc(9px * var(--s));
  height: calc(9px * var(--s));
  opacity: 0;
  animation: lh-twinkle 2.4s ease-in-out infinite;
}

.lh-sparkle-a {
  top: calc(-6px * var(--s));
  right: calc(30px * var(--s));
}

.lh-sparkle-b {
  top: calc(16px * var(--s));
  right: calc(-4px * var(--s));
  width: calc(7px * var(--s));
  height: calc(7px * var(--s));
  animation-delay: 0.7s;
}

.lh-sparkle-c {
  bottom: calc(14px * var(--s));
  left: calc(-5px * var(--s));
  width: calc(6px * var(--s));
  height: calc(6px * var(--s));
  animation-delay: 1.4s;
}

/* ── 未读角标 ─────────────────────────── */
/* 命中盒只负责定位与出入场，倾斜/呼吸交给内层，免得动画的 transform 盖掉 Transition */
.lh-badge {
  position: absolute;
  top: 0;
  right: 0;
  width: calc(40px * var(--s));
  height: calc(36px * var(--s));
  padding: 0;
  border: 0;
  background: none;
  cursor: pointer;
  transform-origin: top right;
}

.lh-badge-tile {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
  border: 1px solid rgba(176, 145, 100, 0.55);
  border-radius: calc(11px * var(--s));
  background-color: #fdf8ec;
  box-shadow:
    0 calc(6px * var(--s)) calc(14px * var(--s)) rgba(20, 12, 4, 0.4),
    inset 0 1px 0 rgba(255, 255, 255, 0.9);
  transform-origin: top right;
  transition: transform 0.18s ease-out;
  animation: lh-breathe 2.8s ease-in-out infinite;
}

.lh-badge-tile svg {
  width: calc(24px * var(--s));
  height: calc(22px * var(--s));
}

.lh-badge:hover .lh-badge-tile {
  animation: none;
  transform: rotate(6deg) scale(1.1);
}

.lh-dot {
  position: absolute;
  top: calc(-3px * var(--s));
  right: calc(-3px * var(--s));
  width: calc(9px * var(--s));
  height: calc(9px * var(--s));
  border-radius: 50%;
  background-color: #e0466f;
  box-shadow: 0 0 0 calc(1px * var(--s)) rgba(255, 255, 255, 0.85);
}

.lh-dot::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background-color: rgba(224, 70, 111, 0.6);
  animation: lh-pulse 1.9s ease-out infinite;
}

/* ── 入场/退场 ────────────────────────── */
.lh-card-enter-active {
  transition:
    opacity 0.28s ease-out,
    transform 0.42s cubic-bezier(0.34, 1.56, 0.64, 1);
}

.lh-card-leave-active {
  transition:
    opacity 0.2s ease-in,
    transform 0.26s cubic-bezier(0.4, 0, 0.9, 0.4);
}

.lh-card-enter-from {
  opacity: 0;
  transform: translate(calc(10px * var(--s)), calc(-8px * var(--s))) rotate(8deg) scale(0.72);
}

.lh-card-leave-to {
  opacity: 0;
  transform: translate(calc(10px * var(--s)), calc(-6px * var(--s))) rotate(6deg) scale(0.72);
}

.lh-badge-enter-active {
  transition:
    opacity 0.22s ease-out 0.1s,
    transform 0.34s cubic-bezier(0.34, 1.56, 0.64, 1) 0.1s;
}

.lh-badge-leave-active {
  transition:
    opacity 0.18s ease-in,
    transform 0.2s ease-in;
}

.lh-badge-enter-from {
  opacity: 0;
  transform: rotate(-10deg) scale(0.4);
}

.lh-badge-leave-to {
  opacity: 0;
  transform: rotate(10deg) scale(0.5);
}

@keyframes lh-float {
  0%,
  100% {
    transform: rotate(-2.5deg) translateY(0);
  }
  50% {
    transform: rotate(-1.6deg) translateY(calc(-2.5px * var(--s)));
  }
}

@keyframes lh-peek {
  0%,
  100% {
    transform: translateY(0);
  }
  50% {
    transform: translateY(-1.2px);
  }
}

@keyframes lh-write {
  from {
    transform: scaleX(0);
    opacity: 0;
  }
  to {
    transform: scaleX(1);
    opacity: 1;
  }
}

@keyframes lh-twinkle {
  0%,
  100% {
    opacity: 0;
    transform: scale(0.4) rotate(0deg);
  }
  45% {
    opacity: 0.95;
    transform: scale(1) rotate(28deg);
  }
}

@keyframes lh-breathe {
  0%,
  100% {
    transform: rotate(6deg) translateY(0) scale(1);
  }
  50% {
    transform: rotate(5deg) translateY(calc(-1.5px * var(--s))) scale(1.05);
  }
}

@keyframes lh-pulse {
  0% {
    opacity: 0.7;
    transform: scale(1);
  }
  70%,
  100% {
    opacity: 0;
    transform: scale(2.4);
  }
}

@media (prefers-reduced-motion: reduce) {
  .lh-paper,
  .lh-env-letter,
  .lh-badge-tile,
  .lh-dot::after {
    animation: none;
  }

  .lh-lines i {
    animation: none;
    transform: none;
    opacity: 1;
  }

  .lh-sparkle {
    animation: none;
    opacity: 0.8;
  }
}
</style>
