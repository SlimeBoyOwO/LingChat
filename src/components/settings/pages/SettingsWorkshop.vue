<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit pane="main" class="max-w-[1240px]" :title="$t('settings.workshop.title')">
      <template #lead>
        <Cloud :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
      </template>

      <template #actions>
        <button
          type="button"
          class="inline-flex shrink-0 items-center gap-1.5 text-sm text-(--stage-accent) underline-offset-4 transition-opacity hover:underline hover:opacity-85"
          :aria-label="$t('settings.workshop.uploadGuide')"
          :title="$t('settings.workshop.uploadGuide')"
          @click="openGuide"
        >
          <BookOpen :size="15" class="shrink-0" />
          <span class="hidden sm:inline">{{ $t("settings.workshop.uploadGuide") }}</span>
        </button>
        <button
          type="button"
          class="stage-icon-btn"
          :aria-label="$t('settings.workshop.refreshList')"
          :title="$t('settings.workshop.refreshList')"
          :disabled="loading"
          @click="load"
        >
          <RefreshCw :size="16" :class="{ 'animate-spin': loading }" />
        </button>
      </template>

      <div class="flex flex-col gap-4">
        <!-- 分类筛选 + 排序 -->
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              class="stage-chip px-3 py-1.5 text-xs"
              :aria-pressed="selectedCategory === null"
              @click="selectedCategory = null"
            >
              {{ $t("settings.workshop.all") }}
            </button>
            <button
              v-for="cat in categories"
              :key="cat.key"
              type="button"
              class="stage-chip px-3 py-1.5 text-xs"
              :aria-pressed="selectedCategory === cat.key"
              @click="selectCategory(cat.key)"
            >
              <span
                class="size-1.5 shrink-0 rounded-full"
                :style="{ backgroundColor: cat.color }"
              />
              {{ cat.label }}
            </button>
            <span class="ms-1 text-xs text-(--muted) tabular-nums">
              {{ filteredDiscussions.length }} / {{ discussions.length }}
            </span>
          </div>

          <div class="stage-segment" role="group">
            <button type="button" :aria-pressed="sortMode === 'hot'" @click="sortMode = 'hot'">
              {{ $t("settings.workshop.hot") }}
            </button>
            <button
              type="button"
              :aria-pressed="sortMode === 'newest'"
              @click="sortMode = 'newest'"
            >
              {{ $t("settings.workshop.newest") }}
            </button>
          </div>
        </div>

        <!-- 加载 / 错误 / 空态 -->
        <p
          v-if="loading"
          class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
        >
          {{ $t("settings.workshop.loadingList") }}
        </p>

        <div v-else-if="error" class="flex flex-col items-center gap-3">
          <p
            class="w-full rounded-xl border border-dashed border-red-400/30 px-6 py-10 text-center text-sm text-red-300"
          >
            {{ error }}
          </p>
          <button type="button" class="stage-btn" @click="load">
            {{ $t("settings.workshop.retry") }}
          </button>
        </div>

        <p
          v-else-if="discussions.length === 0"
          class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
        >
          {{ $t("settings.workshop.empty") }}
        </p>

        <p
          v-else-if="filteredDiscussions.length === 0"
          class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
        >
          {{ $t("settings.workshop.emptyCategory") }}
        </p>

        <template v-else>
          <!-- 没有真实 upvote 数据时提示可用 Token 获取 -->
          <div
            v-if="!hasAnyUpvoteData"
            class="flex items-start gap-3 rounded-xl border border-(--rule) bg-white/5 px-4 py-3 text-xs leading-relaxed text-(--muted)"
          >
            <Info :size="15" class="mt-0.5 shrink-0" />
            <span>
              {{ $t("settings.workshop.upvoteHint1")
              }}<strong class="text-(--ink)">{{ $t("settings.workshop.upvoteHintLink") }}</strong
              >{{ $t("settings.workshop.upvoteHint2") }}
            </span>
          </div>

          <div class="grid grid-cols-1 gap-3 xl:grid-cols-2">
            <article
              v-for="discussion in pagedDiscussions"
              :key="discussion.number"
              class="stage-card stage-card-link group relative flex cursor-pointer items-start p-4"
              @click="openDiscussion(discussion.html_url)"
            >
              <div
                v-if="getCornerIcon(discussion.category.name)"
                class="absolute -top-2 -left-2 z-10 text-(--stage-accent) drop-shadow"
              >
                <component :is="getCornerIcon(discussion.category.name)" :size="18" />
              </div>

              <button
                type="button"
                class="stage-icon-btn absolute top-2 right-2 size-7"
                :aria-label="discussion.title"
                @click.stop="openDiscussion(discussion.html_url)"
              >
                <ExternalLink :size="13" />
              </button>

              <!-- 左侧头像与分类 -->
              <div
                class="flex w-24 shrink-0 flex-col items-center gap-2.5 border-e border-(--rule) pe-4"
              >
                <div class="size-20 shrink-0 overflow-hidden rounded-full border border-(--rule)">
                  <img
                    v-if="discussion.avatar_url"
                    :src="discussion.avatar_url"
                    :alt="discussion.title"
                    class="size-full object-cover transition-transform duration-500 group-hover:scale-110"
                  />
                  <div v-else class="flex size-full items-center justify-center bg-white/5">
                    <img
                      src="@/assets/images/LingChatLogo.webp"
                      alt="Logo"
                      class="size-full scale-130 -rotate-20 object-contain"
                    />
                  </div>
                </div>
                <span
                  class="max-w-full truncate rounded-full border px-2.5 py-0.5 text-xs font-medium"
                  :style="{
                    backgroundColor: getCategoryColor(discussion.category.name) + '22',
                    borderColor: getCategoryColor(discussion.category.name) + '4D',
                    color: getCategoryColor(discussion.category.name),
                  }"
                >
                  {{ getCategoryLabel(discussion.category.name) }}
                </span>
              </div>

              <!-- 右侧内容 -->
              <div class="flex min-w-0 flex-1 flex-col gap-1.5 ps-4">
                <h3 class="line-clamp-2 text-base leading-snug font-bold">
                  {{ discussion.title }}
                </h3>

                <p class="line-clamp-3 flex-1 text-sm leading-relaxed text-(--muted)">
                  {{ getDisplayDescription(discussion) }}
                </p>

                <div
                  v-if="discussion.tags.length > 0"
                  class="flex min-h-5 flex-wrap items-center gap-1.5"
                >
                  <span
                    v-for="(tag, i) in discussion.tags"
                    :key="tag"
                    class="rounded-full border px-2 py-0.5 text-xs font-medium"
                    :style="{
                      backgroundColor: getTagColor(i) + '22',
                      borderColor: getTagColor(i) + '4D',
                      color: getTagColor(i),
                    }"
                  >
                    {{ tag }}
                  </span>
                </div>

                <div
                  class="flex items-center gap-3 border-t border-(--rule) pt-2 text-[11px] text-(--muted)"
                >
                  <span
                    class="flex items-center gap-1"
                    :title="
                      discussion.has_upvotes
                        ? $t('settings.workshop.upvoteTitle')
                        : $t('settings.workshop.reactionTitle')
                    "
                  >
                    <ThumbsUp :size="12" />
                    {{ discussion.has_upvotes ? discussion.upvotes : discussion.reactions_upvotes }}
                  </span>
                  <span class="flex items-center gap-1">
                    <User :size="12" />
                    {{ discussion.author?.login ?? $t("settings.workshop.unknownAuthor") }}
                  </span>
                  <span class="ms-auto flex items-center gap-1">
                    <Clock :size="12" />
                    {{ formatTime(discussion.created_at) }}
                  </span>
                </div>
              </div>
            </article>
          </div>

          <!-- 分页 -->
          <div v-if="totalPages > 1" class="flex items-center justify-between gap-3 pt-1">
            <button
              type="button"
              class="stage-btn"
              :disabled="currentPage <= 1"
              @click="currentPage--"
            >
              {{ $t("settings.shared.prevPage") }}
            </button>
            <span class="text-xs text-(--muted) tabular-nums">
              {{ $t("settings.shared.pageOf", { current: currentPage, total: totalPages }) }}
            </span>
            <button
              type="button"
              class="stage-btn"
              :disabled="currentPage >= totalPages"
              @click="currentPage++"
            >
              {{ $t("settings.shared.nextPage") }}
            </button>
          </div>
        </template>
      </div>
    </GlassSplit>
  </div>
</template>

<script setup lang="ts">
import { BookOpen, Clock, Cloud, ExternalLink, Info, RefreshCw, ThumbsUp, User } from "@lucide/vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import {
  getCategoryColor,
  getCornerIcon,
  getTagColor,
  useCloudWorkshop,
} from "@/composables/settings/useCloudWorkshop";

const {
  discussions,
  loading,
  error,
  selectedCategory,
  currentPage,
  sortMode,
  categories,
  hasAnyUpvoteData,
  filteredDiscussions,
  totalPages,
  pagedDiscussions,
  selectCategory,
  getCategoryLabel,
  getDisplayDescription,
  formatTime,
  openDiscussion,
  load,
} = useCloudWorkshop();

const GUIDE_URL =
  "https://slimeboyowo.github.io/LingBlog/blog/projects/ling-chat/develop/creative_factory";
const openGuide = () => openUrl(GUIDE_URL);
</script>
