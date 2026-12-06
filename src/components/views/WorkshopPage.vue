<template>
  <!-- 云端创意工坊：独立全屏页，主菜单「创意工坊」二级菜单进入（原设置页 workshop 标签迁移） -->
  <div class="workshop-page">
    <!-- 背景层（与主菜单同一张背景图 + 暗色遮罩保证对比度） -->
    <div class="workshop-page__bg"></div>

    <div class="relative z-10 flex h-full w-full flex-col gap-4 p-4 md:p-8">
      <!-- 顶部：返回 + 标题 -->
      <div class="flex shrink-0 items-center justify-between gap-4">
        <button
          class="inline-flex shrink-0 items-center gap-2 rounded-xl border border-white/15 bg-white/8 px-4 py-2 text-[0.9rem] text-white/80 backdrop-blur-xl transition-all duration-200 hover:bg-white/15 hover:text-white"
          @click="goBack"
        >
          ← {{ t("views.menu.back") }}
        </button>
        <h1
          class="flex-1 truncate text-center text-2xl font-bold text-white drop-shadow-[0_2px_8px_rgba(0,0,0,0.6)] md:text-3xl"
        >
          {{ t("views.menu.cloudWorkshop") }}
        </h1>
        <div class="w-16 shrink-0 md:w-20"></div>
      </div>

      <!-- 内容容器（毛玻璃卡片流，原 SettingsWorkshop 内容） -->
      <div
        class="custom-scrollbar min-h-0 flex-1 overflow-y-auto rounded-2xl border border-white/10 bg-white/8 p-4 backdrop-blur-2xl md:p-6"
      >
        <!-- Toolbar: category filter + sort toggle -->
        <div class="mb-5 flex shrink-0 flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              class="cursor-pointer rounded-md border border-transparent bg-white/6 px-3 py-1 text-[13px] font-semibold tracking-[0.3px] text-white/50 transition-all duration-200 ease-in-out hover:bg-white/12 hover:text-white/80 [&.active]:border-(--cat-color,#79d9ff) [&.active]:bg-(--cat-bg,rgba(121,217,255,0.15)) [&.active]:text-(--cat-color,#79d9ff) [&.active]:hover:bg-(--cat-color,#79d9ff) [&.active]:hover:text-white"
              :class="{ active: selectedCategory === null }"
              @click="selectedCategory = null"
            >
              {{ $t("settings.workshop.all") }}
            </button>
            <button
              v-for="cat in categories"
              :key="cat.key"
              class="cursor-pointer rounded-md border border-transparent bg-white/6 px-3 py-1 text-[13px] font-semibold tracking-[0.3px] text-white/50 transition-all duration-200 ease-in-out hover:bg-white/12 hover:text-white/80 [&.active]:border-(--cat-color,#79d9ff) [&.active]:bg-(--cat-bg,rgba(121,217,255,0.15)) [&.active]:text-(--cat-color,#79d9ff) [&.active]:hover:bg-(--cat-color,#79d9ff) [&.active]:hover:text-white"
              :class="{ active: selectedCategory === cat.key }"
              :style="{
                '--cat-color': cat.color,
                '--cat-bg': cat.color + '22',
              }"
              @click="selectCategory(cat.key)"
            >
              {{ cat.label }}
            </button>
            <span class="ml-2 text-sm text-white/40"
              >{{ filteredDiscussions.length }} / {{ discussions.length }}</span
            >
          </div>

          <!-- Sort toggle -->
          <div class="flex items-center gap-1 rounded-lg bg-white/5 p-0.5">
            <button
              class="cursor-pointer rounded-md border-none bg-transparent px-2.5 py-0.75 text-xs font-semibold text-white/40 transition-all duration-200 ease-in-out hover:text-white/70 [&.active]:bg-white/10 [&.active]:text-white"
              :class="{ active: sortMode === 'hot' }"
              @click="sortMode = 'hot'"
            >
              {{ $t("settings.workshop.hot") }}
            </button>
            <button
              class="cursor-pointer rounded-md border-none bg-transparent px-2.5 py-0.75 text-xs font-semibold text-white/40 transition-all duration-200 ease-in-out hover:text-white/70 [&.active]:bg-white/10 [&.active]:text-white"
              :class="{ active: sortMode === 'newest' }"
              @click="sortMode = 'newest'"
            >
              {{ $t("settings.workshop.newest") }}
            </button>
          </div>
        </div>

        <!-- Loading -->
        <div v-if="loading" class="flex items-center justify-center py-12">
          <p class="text-white/60">{{ $t("settings.workshop.loadingList") }}</p>
        </div>

        <!-- Error -->
        <div v-else-if="error" class="flex flex-col items-center justify-center gap-4 py-12">
          <!-- 卡片是亮色玻璃底：用淡红玻璃条 + 深红字，既保证可读又不破坏页面柔和感 -->
          <p
            class="max-w-3xl rounded-xl border border-red-500/25 bg-red-400/15 px-5 py-3 text-center leading-relaxed font-medium text-red-700 backdrop-blur-md"
          >
            {{ error }}
          </p>
          <button
            class="rounded-lg border border-white/25 bg-white/15 px-5 py-2 font-medium text-slate-900 backdrop-blur-md transition-colors hover:bg-white/30"
            @click="load"
          >
            {{ $t("settings.workshop.retry") }}
          </button>
        </div>

        <!-- Empty -->
        <div v-else-if="discussions.length === 0" class="flex items-center justify-center py-12">
          <p class="text-white/50">{{ $t("settings.workshop.empty") }}</p>
        </div>

        <!-- Filtered empty -->
        <div
          v-else-if="filteredDiscussions.length === 0"
          class="flex items-center justify-center py-12"
        >
          <p class="text-white/50">{{ $t("settings.workshop.emptyCategory") }}</p>
        </div>

        <!-- Discussion cards section -->
        <template v-else>
          <!-- Token hint: no real upvote data -->
          <div
            v-if="!hasAnyUpvoteData"
            class="mb-5 flex items-center gap-3 rounded-xl border border-yellow-500/25 bg-yellow-500/10 px-5 py-3 text-sm text-yellow-200/80"
          >
            <span class="text-base">💡</span>
            <span>
              {{ $t("settings.workshop.upvoteHint1")
              }}<strong>{{ $t("settings.workshop.upvoteHintLink") }}</strong
              >{{ $t("settings.workshop.upvoteHint2") }}
            </span>
          </div>

          <div class="grid w-full grid-cols-1 gap-5 xl:grid-cols-2">
            <div
              v-for="discussion in pagedDiscussions"
              :key="discussion.number"
              class="group relative flex cursor-pointer items-start rounded-2xl border border-white/10 bg-white/10 p-5 backdrop-blur-xl transition-all duration-300 hover:-translate-y-0.5 hover:border-white/20 hover:shadow-xl hover:shadow-white/5"
              @click="openDiscussion(discussion.html_url)"
            >
              <!-- Top-left: category icon -->
              <div
                v-if="getCornerIcon(discussion.category.name)"
                class="text-brand absolute -top-2 -left-2 z-10 flex h-6 w-6 -rotate-18 items-center justify-center rounded-full shadow-md"
              >
                <component :is="getCornerIcon(discussion.category.name)" :size="20" />
              </div>

              <!-- Top-right: external link -->
              <button
                class="absolute top-3 right-3 z-10 rounded-full bg-white/5 p-1.5 text-white/40 transition-all hover:bg-white/10 hover:text-white"
                @click.stop="openDiscussion(discussion.html_url)"
              >
                <ExternalLink :size="14" />
              </button>

              <!-- Left: Avatar section -->
              <div
                class="flex w-32 shrink-0 flex-col items-center gap-3 border-r border-white/10 pr-5"
              >
                <div
                  class="h-28 w-28 shrink-0 overflow-hidden rounded-full border-2 border-white/20 shadow-lg"
                >
                  <img
                    v-if="discussion.avatar_url"
                    :src="discussion.avatar_url"
                    :alt="discussion.title"
                    class="h-full w-full object-cover transition-transform duration-500 group-hover:scale-110"
                  />
                  <div v-else class="flex h-full w-full items-center justify-center bg-white/5">
                    <img
                      src="@/assets/images/LingChatLogo.webp"
                      alt="Logo"
                      class="h-full w-full scale-130 -rotate-20 object-contain opacity-100"
                    />
                  </div>
                </div>
                <!-- Category badge -->
                <span
                  class="rounded-full border px-3 py-0.5 text-center text-sm leading-5 font-medium"
                  :style="{
                    backgroundColor: getCategoryColor(discussion.category.name) + '22',
                    borderColor: getCategoryColor(discussion.category.name) + '4D',
                    color: getCategoryColor(discussion.category.name),
                  }"
                >
                  {{ getCategoryLabel(discussion.category.name) }}
                </span>
              </div>

              <!-- Right: Content -->
              <div class="flex h-full min-w-0 flex-1 flex-col py-0.5 pl-4">
                <!-- Title -->
                <h3 class="mb-2 line-clamp-2 text-xl leading-7 font-bold text-white">
                  {{ discussion.title }}
                </h3>

                <!-- Description -->
                <p class="mb-3 line-clamp-4 flex-1 text-base leading-5 text-white/60">
                  {{ getDisplayDescription(discussion) }}
                </p>

                <!-- Footer: tags -->
                <div
                  v-if="discussion.tags.length > 0"
                  class="mb-2 flex min-h-5 flex-wrap items-center gap-1.5"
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

                <!-- Footer: meta info -->
                <div
                  class="flex items-center gap-4 border-t border-white/5 pt-2.5 text-xs text-white/35"
                >
                  <!-- Upvotes -->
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
                  <!-- Author -->
                  <span class="flex items-center gap-1">
                    <User :size="12" />
                    {{ discussion.author?.login ?? $t("settings.workshop.unknownAuthor") }}
                  </span>
                  <!-- Time -->
                  <span class="ml-auto flex items-center gap-1">
                    <Clock :size="12" />
                    {{ formatTime(discussion.created_at) }}
                  </span>
                </div>
              </div>
            </div>
          </div>
        </template>

        <!-- Pagination -->
        <div v-if="totalPages > 1" class="mt-2 flex w-full items-center justify-between px-3 py-2">
          <button
            class="rounded-lg border-none bg-white/8 px-5 py-2 text-base font-medium text-white/60 transition-all duration-200 hover:bg-white/15 hover:text-white disabled:cursor-not-allowed disabled:opacity-30"
            :disabled="currentPage <= 1"
            @click="currentPage--"
          >
            {{ $t("settings.shared.prevPage") }}
          </button>
          <span class="text-base font-medium text-white/60">
            {{ $t("settings.shared.pageOf", { current: currentPage, total: totalPages }) }}
          </span>
          <button
            class="rounded-lg border-none bg-white/8 px-5 py-2 text-base font-medium text-white/60 transition-all duration-200 hover:bg-white/15 hover:text-white disabled:cursor-not-allowed disabled:opacity-30"
            :disabled="currentPage >= totalPages"
            @click="currentPage++"
          >
            {{ $t("settings.shared.nextPage") }}
          </button>
        </div>

        <!-- Refresh button -->
        <div v-if="!loading && !error" class="mt-6 flex justify-center">
          <button
            class="rounded-lg border border-white/5 bg-white/5 px-5 py-1.5 text-sm text-white/40 transition-all hover:border-white/15 hover:bg-white/10 hover:text-white/70"
            @click="load"
          >
            {{ $t("settings.workshop.refreshList") }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { ExternalLink, ThumbsUp, User, Clock } from "@lucide/vue";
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

const { t } = useI18n();
const router = useRouter();

const goBack = () => {
  // 从主菜单（或设置）进入后返回上一页；直接访问时兜底回主菜单
  if (window.history.length > 1) router.back();
  else router.push("/");
};
</script>

<style scoped>
.workshop-page {
  width: 100%;
  height: 100%;
  position: relative;
  overflow: hidden;
}

/* 背景层：与主菜单同一张背景图，加暗色渐变遮罩保证卡片文字对比度 */
.workshop-page__bg {
  position: absolute;
  inset: -10% -10% 0;
  background-image: url("@/assets/images/background2.webp");
  background-size: cover;
  background-position: center;
}

.workshop-page__bg::after {
  content: "";
  position: absolute;
  inset: 0;
  background: linear-gradient(
    180deg,
    rgba(0, 0, 0, 0.45),
    rgba(0, 0, 0, 0.3) 40%,
    rgba(0, 0, 0, 0.55)
  );
}
</style>
