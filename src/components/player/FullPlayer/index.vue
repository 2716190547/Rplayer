<script setup lang="ts">
import { useStatusStore } from "@/stores/status";
import { useMediaStore } from "@/stores/media";
import { useSettingsStore } from "@/stores/settings";
import { usePlaybackTime } from "@/composables/usePlaybackTime";
import { getCurrentTime } from "@/services/playback";
import type { QualityLevel } from "@/utils/quality";
import { useFavorite } from "@/composables/useFavorite";
import { useDownload, buildDownloadQualityItems } from "@/composables/useDownload";
import { usePlaylistPicker } from "@/composables/usePlaylistPicker";
import { useImmersiveMode } from "@/composables/useImmersiveMode";
import { useTimeFormat } from "@/composables/useTimeFormat";
import { useProgressLyric } from "@/composables/useProgressLyric";
import Lyrics from "@/components/player/Lyrics/index.vue";
import AMLLLyrics from "@/components/player/Lyrics/AMLLLyrics.vue";
import PlaylistPickerDialog from "@/components/modals/PlaylistPickerDialog.vue";
import { useWindowControls } from "@/composables/useWindowControls";
import * as player from "@/core/player";
import { openExternal } from "@/utils/url";
import IconFavorite from "~icons/material-symbols/favorite-rounded";
import IconFavoriteOutline from "~icons/material-symbols/favorite-outline-rounded";
import IconLucideListPlus from "~icons/lucide/list-plus";
import IconLucideDownload from "~icons/lucide/download";
import IconLucideDisc3 from "~icons/lucide/disc-3";
import IconLucideListMusic from "~icons/lucide/list-music";
import { useMediaQuery } from "@vueuse/core";

const status = useStatusStore();
const media = useMediaStore();
const settings = useSettingsStore();
const fav = useFavorite();
const isMobile = useMediaQuery("(max-width: 768px)");
const mobileView = ref<"cover" | "lyric">("cover");
const toggleMobileView = (): void => {
  mobileView.value = mobileView.value === "cover" ? "lyric" : "cover";
};
const { enqueue: enqueueDownload } = useDownload();
const { t } = useI18n();
const {
  isPlaying,
  isLoading,
  position,
  duration,
  isPlayerExpanded,
  repeatMode,
  shuffleMode,
  heartMode,
  fmMode,
  showLyric,
} = storeToRefs(status);

const { timeDisplay, toggleTimeFormat } = useTimeFormat();
const { snapToNearestLyric } = useProgressLyric();

const lyricRef = ref<InstanceType<typeof Lyrics> | InstanceType<typeof AMLLLyrics>>();
const lyricMounted = ref(false);
const initialLyricTimeMs = ref(0);

/** 加载中的歌曲使用队列当前项兜底，避免全屏播放器出现空白。 */
const displayTrack = computed(() => media.track ?? status.currentTrack);
const hasLyric = computed(() => media.parsedLyric.length > 0 || media.lyricLoading);
const hasTrack = computed(() => !!displayTrack.value);

/** 精确播放时间（毫秒） */
const { start: startTick, stop: stopTick } = usePlaybackTime((currentMs) => {
  if (!status.trackLoading && !media.lyricLoading) {
    lyricRef.value?.setCurrentTime(currentMs + status.lyricOffsetMs, player.isSeeking());
  }
});

/** 展开后 */
const onAfterEnter = () => {
  initialLyricTimeMs.value = getCurrentTime() + status.lyricOffsetMs;
  lyricMounted.value = true;
  nextTick(() => {
    lyricRef.value?.resume();
    startTick();
  });
};

/** 收起前 */
const onBeforeLeave = () => {
  lyricRef.value?.freeze();
  stopTick();
};

/** 收起后 */
const onAfterLeave = () => {
  lyricMounted.value = false;
};

// 全屏展开时同步移动端/浏览器背景色为深色，避免浅色模式下底部安全区或过渡露白
let prevBodyBg = "";
let prevHtmlBg = "";
let prevThemeMeta = "";

watch(
  isPlayerExpanded,
  (expanded) => {
    if (typeof window === "undefined" || (window as any).__TAURI_INTERNALS__) return;
    const metaTheme = document.querySelector('meta[name="theme-color"]:not([media])');
    if (expanded) {
      prevBodyBg = document.body?.style.backgroundColor || "";
      prevHtmlBg = document.documentElement.style.backgroundColor || "";
      prevThemeMeta = metaTheme?.getAttribute("content") || "";

      if (document.body) document.body.style.backgroundColor = "#101014";
      document.documentElement.style.backgroundColor = "#101014";
      metaTheme?.setAttribute("content", "#101014");
    } else {
      if (document.body) document.body.style.backgroundColor = prevBodyBg;
      document.documentElement.style.backgroundColor = prevHtmlBg;
      if (metaTheme && prevThemeMeta) {
        metaTheme.setAttribute("content", prevThemeMeta);
      }
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  if (typeof window === "undefined" || (window as any).__TAURI_INTERNALS__) return;
  if (prevBodyBg && document.body) document.body.style.backgroundColor = prevBodyBg;
  if (prevHtmlBg) document.documentElement.style.backgroundColor = prevHtmlBg;
});

// 重新挂载时，刷新初始时间
watch(hasLyric, (value) => {
  if (value && lyricMounted.value) {
    initialLyricTimeMs.value = getCurrentTime() + status.lyricOffsetMs;
  }
});

// 歌词变化时先推送精确时间
watch(
  () => media.parsedLyric,
  () => lyricRef.value?.setCurrentTime(getCurrentTime() + status.lyricOffsetMs),
);

// 切换歌词引擎时，重新计算初始并推送时间
watch(
  () => settings.lyric.engine,
  () => {
    initialLyricTimeMs.value = getCurrentTime() + status.lyricOffsetMs;
    nextTick(() => {
      lyricRef.value?.setCurrentTime(getCurrentTime() + status.lyricOffsetMs);
      if (isPlaying.value) lyricRef.value?.resume();
    });
  },
);

const fullscreenCover = computed(() => settings.player.coverLayout === "fullscreen");

const coverCentered = computed(() => {
  if (fullscreenCover.value || status.fullQueueOpen) return false;
  return !showLyric.value || (settings.player.autoCenterCover && !hasLyric.value);
});

const handleLyricSeek = async (timeMs: number): Promise<void> => {
  await player.seek(timeMs);
  if (!isPlaying.value) await player.play();
};

const springConfig = computed(() => ({
  mass: settings.lyric.springMass,
  damping: settings.lyric.springDamping,
  stiffness: settings.lyric.springStiffness,
}));

const lyricFontSize = computed(() =>
  settings.lyric.adaptiveFontSize
    ? `calc(${settings.lyric.fontSize} / 1080 * 100vh)`
    : `${settings.lyric.fontSize}px`,
);

const { immersive, wake, onPlayerMouseEnter, onPlayerMouseLeave, onMainMove, onBarEnter, onBarLeave } =
  useImmersiveMode(isPlayerExpanded);

const { isFullscreen, toggleFullscreen } = useWindowControls();

const canDownload = computed(
  () =>
    !!displayTrack.value &&
    displayTrack.value.source !== "local" &&
    settings.system.download.enabled,
);

const downloadQualityItems = computed(() =>
  buildDownloadQualityItems(t("download.qualityDefault")),
);

const onDownloadSelect = (key: string): void => {
  if (!displayTrack.value) return;
  void enqueueDownload(displayTrack.value, key ? { quality: key as QualityLevel } : {});
};

const collapse = (): void => {
  isPlayerExpanded.value = false;
};

const onSeekDragEnd = (value: number): void => {
  player.seek(snapToNearestLyric(value));
};

const {
  open: pickerOpen,
  tracks: pickerTracks,
  mode: pickerMode,
  openPicker,
} = usePlaylistPicker();

const lyricToggleDisabled = computed(() => !hasLyric.value || fullscreenCover.value);
const lyricToggleActive = computed(
  () => showLyric.value && hasLyric.value && !status.fullQueueOpen && !fullscreenCover.value,
);

const toggleLyric = (): void => {
  if (status.fullQueueOpen) {
    status.fullQueueOpen = false;
    showLyric.value = true;
  } else {
    showLyric.value = !showLyric.value;
  }
};

const showComments = (): void => {
  if (displayTrack.value) status.showComments(displayTrack.value);
};
</script>

<template>
  <Teleport to="body">
    <Transition
      appear
      enter-active-class="transition-transform duration-500 ease-[cubic-bezier(0.7,0,0.3,1)]"
      leave-active-class="transition-transform duration-500 ease-[cubic-bezier(0.7,0,0.3,1)]"
      enter-from-class="translate-y-full"
      leave-to-class="translate-y-full"
      @after-enter="onAfterEnter"
      @before-leave="onBeforeLeave"
      @after-leave="onAfterLeave"
    >
      <div
        v-if="isPlayerExpanded"
        class="fixed inset-0 w-full z-200 text-cover"
        :class="[
          immersive ? 'cursor-none [&_*]:!cursor-none' : '',
          !isMobile && !isFullscreen
            ? 'rounded-xl overflow-hidden min-h-screen min-h-100dvh h-100dvh'
            : 'rounded-none h-full min-h-full',
        ]"
        style="--lp-color: rgb(var(--s-cover))"
        @mouseenter="onPlayerMouseEnter"
        @mouseleave="onPlayerMouseLeave"
        @click="wake"
        @touchstart.passive="wake"
      >
        <!-- 背景 -->
        <div
          class="absolute inset-x-0 top-0 -z-1 overflow-hidden pointer-events-none"
          :class="isMobile ? '-bottom-[max(env(safe-area-inset-bottom,0px),80px)]' : 'bottom-0'"
        >
          <PlayerBackground />
        </div>
        <!-- 全屏封面 -->
        <div v-if="fullscreenCover" class="absolute inset-y-0 left-0 w-[60%]">
          <PlayerCover fullscreen />
        </div>
        <!-- 底部频谱 -->
        <BottomSpectrum
          v-if="isPlayerExpanded && settings.player.enableSpectrum"
          :show="isPlaying && immersive"
        />
        <!-- 顶/底栏渐变遮罩（全屏封面模式） -->
        <div
          v-if="fullscreenCover"
          class="cover-mask-top absolute top-0 inset-x-0 h-20 z-5 pointer-events-none transition-opacity duration-400"
          :class="immersive ? 'opacity-0' : 'opacity-100'"
        />
        <div
          v-if="fullscreenCover"
          class="cover-mask-bottom absolute bottom-0 inset-x-0 h-48 z-5 pointer-events-none transition-opacity duration-400"
          :class="immersive ? 'opacity-0' : 'opacity-100'"
        />
        <!-- 顶栏 -->
        <div
          class="absolute top-0 inset-x-0 z-20 app-drag-region transition-opacity duration-400 flex items-center justify-between px-3 pt-[env(safe-area-inset-top,0px)] h-[calc(env(safe-area-inset-top,0px)+3.5rem)]"
          :class="immersive ? 'opacity-0 pointer-events-none' : 'opacity-100'"
          @mouseenter="onBarEnter"
          @mouseleave="onBarLeave"
        >
          <!-- 桌面左侧 -->
          <div class="hidden md:flex app-no-drag items-center gap-2">
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="40"
              :disabled="lyricToggleDisabled"
              :class="lyricToggleActive ? 'opacity-100' : 'opacity-40'"
              @click="toggleLyric"
            >
              <template #icon><IconLucideTextQuote /></template>
            </SButton>
          </div>

          <!-- 移动端左侧：收起按钮 -->
          <div class="md:hidden app-no-drag flex items-center">
            <SButton type="cover" variant="ghost" circle :size="40" @click="collapse">
              <template #icon><IconLucideChevronDown class="size-6" /></template>
            </SButton>
          </div>

          <!-- 移动端中间：当前歌曲简要标题与歌手（可点击切换封面与歌词） -->
          <div
            v-if="isMobile"
            class="flex flex-col items-center min-w-0 max-w-[55%] cursor-pointer active:opacity-70 transition-opacity"
            @click="toggleMobileView"
          >
            <span class="text-sm font-semibold text-cover truncate max-w-full leading-tight">
              {{ displayTrack?.title || "SPlayer" }}
            </span>
            <span class="text-xs text-cover/70 truncate max-w-full leading-tight mt-0.5">
              {{ displayTrack?.artist || "" }}
            </span>
          </div>

          <!-- 移动端右侧：切换封面/歌词视图 -->
          <div class="md:hidden app-no-drag flex items-center gap-1">
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="40"
              @click="toggleMobileView"
            >
              <template #icon>
                <IconLucideTextQuote v-if="mobileView === 'cover'" class="size-5" />
                <IconLucideDisc3 v-else class="size-5" />
              </template>
            </SButton>
          </div>

          <!-- 桌面右侧：全屏与窗口控制 -->
          <div class="hidden md:flex app-no-drag items-center gap-3">
            <SButton type="cover" variant="ghost" circle :size="40" @click="toggleFullscreen">
              <template #icon>
                <IconLucideMinimize v-if="isFullscreen" />
                <IconLucideMaximize v-else />
              </template>
            </SButton>
            <WindowControls cover />
          </div>
        </div>
        <!-- 移动端主区域 (竖屏单列响应式视图) -->
        <div
          v-if="isMobile"
          class="absolute inset-x-0 px-4 overflow-hidden flex flex-col items-center justify-center z-10 top-[calc(env(safe-area-inset-top,0px)+3.5rem)] bottom-[calc(max(env(safe-area-inset-bottom,0px),1.25rem)+11.5rem)]"
        >
          <!-- 封面视图 -->
          <div
            v-if="mobileView === 'cover' && !status.fullQueueOpen"
            class="flex flex-col items-center justify-center w-full h-full max-w-xs mx-auto gap-6 cursor-pointer select-none"
            @click="toggleMobileView"
          >
            <div class="relative w-[min(68vw,280px)] h-[min(68vw,280px)] rounded-3xl shadow-2xl overflow-hidden shrink-0">
              <PlayerCover />
            </div>
            <div class="w-full text-center px-2">
              <PlayerData align="center" />
            </div>
          </div>

          <!-- 歌词视图 -->
          <div
            v-else-if="mobileView === 'lyric' && !status.fullQueueOpen"
            class="relative w-full h-full"
            :style="{
              fontSize: lyricFontSize,
              fontWeight: String(settings.lyric.fontWeight),
              fontFamily: settings.lyric.fontFamily || undefined,
              mixBlendMode: settings.lyric.lyricBlendMode,
            }"
          >
            <AMLLLyrics
              v-if="lyricMounted && hasLyric && settings.lyric.engine === 'amll'"
              ref="lyricRef"
              :lyric-lines="media.parsedLyric"
              :initial-time="initialLyricTimeMs"
              :playing="isPlaying"
              :align-position="settings.lyric.alignPosition"
              :word-fade-width="settings.lyric.wordFadeWidth"
              :hide-passed-lines="settings.lyric.hidePassedLines"
              :enable-blur="settings.lyric.enableBlur"
              :show-translation="settings.lyric.showTranslation"
              :show-line-romanization="settings.lyric.amllShowLineRomanization"
              :show-word-romanization="settings.lyric.amllShowWordRomanization"
              @seek="handleLyricSeek"
            />
            <Lyrics
              v-else-if="lyricMounted && hasLyric"
              ref="lyricRef"
              :lyric-lines="media.parsedLyric"
              :initial-time="initialLyricTimeMs"
              :playing="isPlaying"
              :align-position="settings.lyric.alignPosition"
              :word-fade-width="settings.lyric.wordFadeWidth"
              :spring-config="springConfig"
              :inactive-alpha="settings.lyric.inactiveAlpha"
              :hide-passed-lines="settings.lyric.hidePassedLines"
              :enable-blur="settings.lyric.enableBlur"
              :enable-word-highlight="settings.lyric.enableWordHighlight"
              :enable-float-animation="settings.lyric.enableFloatAnimation"
              :enable-emphasize-effect="settings.lyric.enableEmphasizeEffect"
              :show-translation="settings.lyric.showTranslation"
              :show-romanization="settings.lyric.showRomanization"
              @seek="handleLyricSeek"
            />
            <div
              v-else-if="lyricMounted"
              class="w-full h-full flex items-center justify-center text-cover/40 text-base"
              @click="toggleMobileView"
            >
              暂无歌词（点击返回封面）
            </div>
          </div>

          <!-- 播放队列 -->
          <div v-else-if="status.fullQueueOpen" class="w-full h-full">
            <QueuePanel @close="status.fullQueueOpen = false" />
          </div>
        </div>

        <!-- 桌面主区域 -->
        <div v-else class="absolute top-14 inset-x-0 bottom-20" @mousemove="onMainMove">
          <!-- 左侧 -->
          <div
            v-if="!fullscreenCover"
            class="absolute inset-y-0 left-0 w-[45%] flex items-center justify-center px-12 transition-transform duration-600 ease-[cubic-bezier(0.4,0,0.2,1)]"
            :style="coverCentered ? 'transform: translateX(calc(100% * 11 / 18))' : undefined"
          >
            <div class="relative w-[clamp(200px,85%,50vh)] -translate-y-[11vh]">
              <Transition name="scale-switch" mode="out-in">
                <div :key="displayTrack?.id">
                  <PlayerCover />
                  <div class="absolute top-full left-0 w-full pt-6">
                    <PlayerData align="left" />
                  </div>
                </div>
              </Transition>
            </div>
          </div>
          <!-- 右侧 -->
          <div
            class="group absolute inset-y-0 right-0 pr-20 flex flex-col transition-opacity duration-600 ease-[cubic-bezier(0.4,0,0.2,1)]"
            :class="[
              fullscreenCover ? 'w-1/2' : 'w-[55%]',
              coverCentered || status.fullQueueOpen
                ? 'opacity-0 pointer-events-none'
                : 'opacity-100',
            ]"
          >
            <!-- 全屏封面 -->
            <div
              v-if="fullscreenCover"
              class="shrink-0 pt-2 pb-6 pl-[calc(1em-0.5rem)]"
              :style="{ fontSize: lyricFontSize }"
            >
              <PlayerData align="left" simple />
            </div>
            <!-- 歌词容器 -->
            <div
              class="lyric-area relative flex-1 min-h-0"
              :style="{
                fontSize: lyricFontSize,
                fontWeight: String(settings.lyric.fontWeight),
                fontFamily: settings.lyric.fontFamily || undefined,
                '--lyric-font-zh': settings.lyric.fontFamilyChinese || undefined,
                '--lyric-font-ja': settings.lyric.fontFamilyJapanese || undefined,
                '--lyric-font-ko': settings.lyric.fontFamilyKorean || undefined,
                '--lyric-font-latin': settings.lyric.fontFamilyLatin || undefined,
                mixBlendMode: settings.lyric.lyricBlendMode,
              }"
            >
              <AMLLLyrics
                v-if="lyricMounted && hasLyric && settings.lyric.engine === 'amll'"
                ref="lyricRef"
                :lyric-lines="media.parsedLyric"
                :initial-time="initialLyricTimeMs"
                :playing="isPlaying"
                :align-position="settings.lyric.alignPosition"
                :word-fade-width="settings.lyric.wordFadeWidth"
                :hide-passed-lines="settings.lyric.hidePassedLines"
                :enable-blur="settings.lyric.enableBlur"
                :show-translation="settings.lyric.showTranslation"
                :show-line-romanization="settings.lyric.amllShowLineRomanization"
                :show-word-romanization="settings.lyric.amllShowWordRomanization"
                @seek="handleLyricSeek"
              >
                <template #bottom>
                  <div v-if="media.lyricAuthors.length > 0" class="lyric-credit-line">
                    <span class="lyric-credit-prefix">{{ $t("player.lyricCredit") }}</span>
                    <template v-for="(author, idx) in media.lyricAuthors" :key="author">
                      <span v-if="idx > 0" class="mx-1">,</span>
                      <span
                        class="lp-content lyric-credit"
                        @click.stop="openExternal(`https://github.com/${author}`)"
                      >
                        {{ "@" + author }}
                      </span>
                    </template>
                  </div>
                </template>
              </AMLLLyrics>
              <Lyrics
                v-else-if="lyricMounted && hasLyric"
                ref="lyricRef"
                :lyric-lines="media.parsedLyric"
                :initial-time="initialLyricTimeMs"
                :playing="isPlaying"
                :align-position="settings.lyric.alignPosition"
                :word-fade-width="settings.lyric.wordFadeWidth"
                :spring-config="springConfig"
                :inactive-alpha="settings.lyric.inactiveAlpha"
                :hide-passed-lines="settings.lyric.hidePassedLines"
                :enable-blur="settings.lyric.enableBlur"
                :enable-word-highlight="settings.lyric.enableWordHighlight"
                :enable-float-animation="settings.lyric.enableFloatAnimation"
                :enable-emphasize-effect="settings.lyric.enableEmphasizeEffect"
                :show-translation="settings.lyric.showTranslation"
                :show-romanization="settings.lyric.showRomanization"
                @seek="handleLyricSeek"
              >
                <template #bottom>
                  <div v-if="media.lyricAuthors.length > 0" class="lyric-credit-line">
                    <span class="lyric-credit-prefix">{{ $t("player.lyricCredit") }}</span>
                    <template v-for="(author, idx) in media.lyricAuthors" :key="author">
                      <span v-if="idx > 0" class="mx-1">,</span>
                      <span
                        class="lp-content lyric-credit"
                        @click.stop="openExternal(`https://github.com/${author}`)"
                      >
                        {{ "@" + author }}
                      </span>
                    </template>
                  </div>
                </template>
              </Lyrics>
              <div
                v-else-if="lyricMounted"
                class="w-full h-full flex items-center justify-center text-cover/30"
              >
                暂无歌词
              </div>
            </div>
            <!-- 歌词侧边工具栏 -->
            <LyricActions :immersive="immersive" />
          </div>
          <!-- 播放队列 -->
          <div
            class="absolute inset-y-0 right-0 pl-4 py-6 flex items-center"
            :class="[
              fullscreenCover ? 'w-1/2' : 'w-[55%]',
              status.fullQueueOpen ? '' : 'pointer-events-none',
            ]"
          >
            <Transition
              enter-active-class="transition-opacity duration-600 ease-[cubic-bezier(0.4,0,0.2,1)]"
              enter-from-class="opacity-0"
              leave-active-class="transition-opacity duration-600 ease-[cubic-bezier(0.4,0,0.2,1)]"
              leave-to-class="opacity-0"
            >
              <div v-if="status.fullQueueOpen" class="w-full h-full">
                <QueuePanel @close="status.fullQueueOpen = false" />
              </div>
            </Transition>
          </div>
        </div>
        <!-- 移动端专属底栏 (竖屏控件) -->
        <div
          v-if="isMobile"
          class="absolute bottom-0 inset-x-0 z-20 flex flex-col gap-2 px-5 pb-[calc(max(env(safe-area-inset-bottom,0px),1.25rem)+0.75rem)] pt-2 bg-gradient-to-t from-black/80 via-black/50 to-transparent transition-opacity duration-400"
          :class="immersive ? 'opacity-0 pointer-events-none' : 'opacity-100'"
        >
          <!-- 进度条与时间 -->
          <div class="flex items-center gap-2 w-full">
            <span
              class="text-xs text-cover/60 tabular-nums min-w-8 text-center cursor-pointer"
              @click="toggleTimeFormat"
            >
              {{ timeDisplay[0] }}
            </span>
            <SSlider
              v-model="position"
              :min="0"
              :max="duration"
              :step="100"
              :always-show-thumb="false"
              cover
              class="flex-1"
              @drag-end="onSeekDragEnd"
            />
            <span
              class="text-xs text-cover/60 tabular-nums min-w-8 text-center cursor-pointer"
              @click="toggleTimeFormat"
            >
              {{ timeDisplay[1] }}
            </span>
          </div>

          <!-- 主控制按钮行 -->
          <div class="flex items-center justify-between w-full px-2">
            <!-- 播放模式 -->
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="40"
              @click="
                fmMode
                  ? player.dislikeFmTrack()
                  : heartMode
                    ? player.exitHeartMode()
                    : player.toggleShuffleMode()
              "
            >
              <template #icon>
                <IconLucideHeartOff v-if="fmMode" />
                <IconSpHeartMode v-else-if="heartMode" />
                <IconLucideShuffle v-else-if="shuffleMode === 'on'" />
                <IconSpPlayOrder v-else />
              </template>
            </SButton>

            <!-- 上一曲 -->
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="44"
              :disabled="!hasTrack || fmMode"
              @click="player.prevTrack()"
            >
              <template #icon><IconLucideSkipBack class="size-6" /></template>
            </SButton>

            <!-- 播放 / 暂停 (大按键) -->
            <SButton
              type="cover"
              variant="secondary"
              circle
              :size="56"
              :loading="isLoading"
              :disabled="!hasTrack && !isLoading"
              @click="player.togglePlay()"
            >
              <template #icon>
                <SIconSwap :active="isPlaying">
                  <template #on><IconLucidePause class="size-7" /></template>
                  <template #off><IconLucidePlay class="size-7 translate-x-0.5" /></template>
                </SIconSwap>
              </template>
            </SButton>

            <!-- 下一曲 -->
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="44"
              :disabled="!hasTrack"
              @click="player.nextTrack()"
            >
              <template #icon><IconLucideSkipForward class="size-6" /></template>
            </SButton>

            <!-- 循环模式 -->
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="40"
              :disabled="fmMode"
              :class="fmMode ? 'opacity-40' : 'opacity-100'"
              @click="player.cycleRepeatMode()"
            >
              <template #icon>
                <IconLucideInfinity v-if="fmMode" />
                <IconLucideRepeat1 v-else-if="repeatMode === 'one'" />
                <IconLucideRepeat v-else />
              </template>
            </SButton>
          </div>

          <!-- 底部次级操作栏：喜欢、评论、加歌单、播放队列 -->
          <div class="flex items-center justify-around w-full pt-1">
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="36"
              :disabled="!hasTrack"
              @click="fav.toggle(displayTrack)"
            >
              <template #icon>
                <SIconSwap :active="fav.isLiked(displayTrack)">
                  <template #on><IconFavorite class="text-primary size-5" /></template>
                  <template #off><IconFavoriteOutline class="size-5" /></template>
                </SIconSwap>
              </template>
            </SButton>
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="36"
              :disabled="!hasTrack"
              @click="showComments"
            >
              <template #icon><IconLucideMessageCircle class="size-5" /></template>
            </SButton>
            <SButton
              v-if="displayTrack?.source === 'local' || displayTrack?.source === 'netease'"
              type="cover"
              variant="ghost"
              circle
              :size="36"
              @click="displayTrack && openPicker([displayTrack])"
            >
              <template #icon><IconLucideListPlus class="size-5" /></template>
            </SButton>
            <SButton
              type="cover"
              variant="ghost"
              circle
              :size="36"
              @click="status.fullQueueOpen = !status.fullQueueOpen"
            >
              <template #icon><IconLucideListMusic class="size-5" /></template>
            </SButton>
          </div>
        </div>

        <!-- 桌面底栏 -->
        <div
          v-else
          class="absolute bottom-0 inset-x-0 h-20 z-10 flex items-center gap-4 px-4 transition-opacity duration-400"
          :class="immersive ? 'opacity-0 pointer-events-none' : 'opacity-100'"
          @mouseenter="onBarEnter"
          @mouseleave="onBarLeave"
        >
          <div class="flex-1 min-w-0 flex items-center justify-start gap-2">
            <SButton type="cover" variant="ghost" size="large" circle @click="collapse">
              <template #icon><IconLucideChevronDown /></template>
            </SButton>
            <SButton
              type="cover"
              variant="ghost"
              size="large"
              circle
              :disabled="!hasTrack"
              @click="fav.toggle(displayTrack)"
            >
              <template #icon>
                <SIconSwap :active="fav.isLiked(displayTrack)">
                  <template #on><IconFavorite /></template>
                  <template #off><IconFavoriteOutline /></template>
                </SIconSwap>
              </template>
            </SButton>
            <SButton
              type="cover"
              variant="ghost"
              size="large"
              circle
              :disabled="!hasTrack"
              @click="showComments"
            >
              <template #icon><IconLucideMessageCircle /></template>
            </SButton>
            <SButton
              v-if="displayTrack?.source === 'local' || displayTrack?.source === 'netease'"
              type="cover"
              variant="ghost"
              size="large"
              circle
              @click="displayTrack && openPicker([displayTrack])"
            >
              <template #icon><IconLucideListPlus /></template>
            </SButton>
            <SDropdownMenu
              v-if="canDownload"
              :items="downloadQualityItems"
              cover
              side="top"
              align="start"
              @select="onDownloadSelect"
            >
              <template #trigger>
                <SButton type="cover" variant="ghost" size="large" circle>
                  <template #icon><IconLucideDownload /></template>
                </SButton>
              </template>
            </SDropdownMenu>
          </div>
          <div class="shrink-0 flex flex-col items-center gap-1 w-[clamp(360px,35%,480px)]">
            <div class="flex items-center gap-3">
              <SButton
                type="cover"
                variant="ghost"
                circle
                @click="
                  fmMode
                    ? player.dislikeFmTrack()
                    : heartMode
                      ? player.exitHeartMode()
                      : player.toggleShuffleMode()
                "
              >
                <template #icon>
                  <IconLucideHeartOff v-if="fmMode" />
                  <IconSpHeartMode v-else-if="heartMode" />
                  <IconLucideShuffle v-else-if="shuffleMode === 'on'" />
                  <IconSpPlayOrder v-else />
                </template>
              </SButton>
              <SButton
                type="cover"
                variant="ghost"
                circle
                :disabled="!hasTrack || fmMode"
                @click="player.prevTrack()"
              >
                <template #icon><IconLucideSkipBack /></template>
              </SButton>
              <SButton
                type="cover"
                variant="secondary"
                size="large"
                circle
                :loading="isLoading"
                :disabled="!hasTrack && !isLoading"
                @click="player.togglePlay()"
              >
                <template #icon>
                  <SIconSwap :active="isPlaying">
                    <template #on><IconLucidePause /></template>
                    <template #off><IconLucidePlay /></template>
                  </SIconSwap>
                </template>
              </SButton>
              <SButton
                type="cover"
                variant="ghost"
                circle
                :disabled="!hasTrack"
                @click="player.nextTrack()"
              >
                <template #icon><IconLucideSkipForward /></template>
              </SButton>
              <SButton
                type="cover"
                variant="ghost"
                circle
                :disabled="fmMode"
                :class="fmMode ? 'opacity-40' : 'opacity-100'"
                @click="player.cycleRepeatMode()"
              >
                <template #icon>
                  <IconLucideInfinity v-if="fmMode" />
                  <IconLucideRepeat1 v-else-if="repeatMode === 'one'" />
                  <IconLucideRepeat v-else />
                </template>
              </SButton>
            </div>
            <div class="flex items-center gap-2 w-full">
              <span
                class="text-xs text-cover/50 tabular-nums min-w-9 text-center cursor-pointer px-1.5 py-0.5 rounded-md transition-colors hover:bg-cover/10"
                @click="toggleTimeFormat"
              >
                {{ timeDisplay[0] }}
              </span>
              <SSlider
                v-model="position"
                :min="0"
                :max="duration"
                :step="100"
                :always-show-thumb="false"
                cover
                class="flex-1"
                @drag-end="onSeekDragEnd"
              />
              <span
                class="text-xs text-cover/50 tabular-nums min-w-9 text-center cursor-pointer px-1.5 py-0.5 rounded-md transition-colors hover:bg-cover/10"
                @click="toggleTimeFormat"
              >
                {{ timeDisplay[1] }}
              </span>
            </div>
          </div>
          <div class="flex-1 min-w-0 flex items-center justify-end">
            <Toolbar cover />
          </div>
        </div>
      </div>
    </Transition>
    <PlaylistPickerDialog v-model:open="pickerOpen" :mode="pickerMode" :tracks="pickerTracks" />
  </Teleport>
</template>

<style scoped>
.lyric-area {
  filter: drop-shadow(0px 4px 6px rgba(0, 0, 0, 0.2));
  mask: linear-gradient(
    180deg,
    hsla(0, 0%, 100%, 0) 0,
    hsla(0, 0%, 100%, 0.6) 5%,
    #fff 10%,
    #fff 75%,
    hsla(0, 0%, 100%, 0.6) 85%,
    hsla(0, 0%, 100%, 0)
  );
}

/* 顶部/底部遮罩：多段非线性 alpha，避免暗色渐变出色阶 */
.cover-mask-top {
  background-image: linear-gradient(
    to bottom,
    rgba(0, 0, 0, 0.5) 0%,
    rgba(0, 0, 0, 0.44) 12%,
    rgba(0, 0, 0, 0.36) 25%,
    rgba(0, 0, 0, 0.27) 40%,
    rgba(0, 0, 0, 0.18) 55%,
    rgba(0, 0, 0, 0.1) 70%,
    rgba(0, 0, 0, 0.04) 85%,
    rgba(0, 0, 0, 0) 100%
  );
}

.cover-mask-bottom {
  background-image: linear-gradient(
    to top,
    rgba(0, 0, 0, 0.5) 0%,
    rgba(0, 0, 0, 0.44) 12%,
    rgba(0, 0, 0, 0.36) 25%,
    rgba(0, 0, 0, 0.27) 40%,
    rgba(0, 0, 0, 0.18) 55%,
    rgba(0, 0, 0, 0.1) 70%,
    rgba(0, 0, 0, 0.04) 85%,
    rgba(0, 0, 0, 0) 100%
  );
}

.lyric-credit-line {
  font-size: max(0.5em, 10px);
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  justify-content: flex-start;
  text-align: left;
  width: 100%;
}

.lyric-credit {
  margin-left: 0.5em;
}
</style>
