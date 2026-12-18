<script setup lang="ts">
import { useStatusStore } from "@/stores/status";
import { useSettingsStore } from "@/stores/settings";
import { useMediaStore } from "@/stores/media";
import { useFavorite } from "@/composables/useFavorite";
import { usePlaylistPicker } from "@/composables/usePlaylistPicker";
import { useTrackMenu } from "@/composables/useTrackMenu";
import { useDownload } from "@/composables/useDownload";
import { useProgressLyric } from "@/composables/useProgressLyric";
import * as player from "@/core/player";
import IconFavorite from "~icons/material-symbols/favorite-rounded";
import IconFavoriteOutline from "~icons/material-symbols/favorite-outline-rounded";
import IconLucideMoreHorizontal from "~icons/lucide/more-horizontal";
import IconLucidePlay from "~icons/lucide/play";
import IconLucidePause from "~icons/lucide/pause";
import IconLucideSkipForward from "~icons/lucide/skip-forward";
import IconLucideListMusic from "~icons/lucide/list-music";
import { useMediaQuery } from "@vueuse/core";

const status = useStatusStore();
const settings = useSettingsStore();
const media = useMediaStore();
const fav = useFavorite();
const isMobile = useMediaQuery("(max-width: 768px)");
const { position, duration, isPlaying, isLoading } = storeToRefs(status);
const { formatTooltip, snapToNearestLyric } = useProgressLyric();

/** 是否是浮动模式 */
const isFloating = computed(() => settings.appearance.layoutMode === "floating");
/** 是否显示进度条提示 */
const showTooltip = computed(() => settings.player.showProgressTooltip);

const onSeekDragEnd = (value: number): void => {
  const snappedValue = snapToNearestLyric(value);
  player.seek(snappedValue);
};

/** 添加到歌单 */
const {
  open: pickerOpen,
  tracks: pickerTracks,
  mode: pickerMode,
  openPicker,
} = usePlaylistPicker();

/** 歌曲菜单 */
const { enqueue: enqueueDownload } = useDownload();
const { items: menuItems, handleSelect: onMenuSelect } = useTrackMenu(toRef(media, "track"), {
  hidePlayActions: true,
  onAddToPlaylist: (track) => openPicker([track]),
  onDownload: (track, quality) => void enqueueDownload(track, { quality }),
});
</script>

<template>
  <!-- 移动端专属 Mini Player 布局 -->
  <div v-if="isMobile" class="relative h-full flex flex-col justify-center px-3">
    <!-- 顶部进度指示条 -->
    <div class="absolute left-0 right-0 top-0 -translate-y-1/2 z-10">
      <SSlider
        v-model="position"
        :min="0"
        :max="duration"
        :step="100"
        :track-height="2.5"
        :thumb-size="10"
        :always-show-thumb="false"
        @drag-end="onSeekDragEnd"
      />
    </div>

    <div class="flex items-center justify-between gap-2 h-full">
      <TrackInfo compact class="flex-1 min-w-0" />

      <!-- 移动端操作按钮 -->
      <div class="flex items-center gap-1 shrink-0">
        <SButton
          type="primary"
          variant="text"
          circle
          :size="36"
          :icon-size="18"
          @click.stop="fav.toggle(media.track)"
        >
          <template #icon>
            <SIconSwap :active="fav.isLiked(media.track)">
              <template #on><IconFavorite class="text-primary" /></template>
              <template #off><IconFavoriteOutline /></template>
            </SIconSwap>
          </template>
        </SButton>
        <SButton
          type="primary"
          variant="filled"
          circle
          :size="38"
          :icon-size="18"
          :loading="isLoading"
          @click.stop="player.togglePlay()"
        >
          <template #icon>
            <SIconSwap :active="isPlaying">
              <template #on><IconLucidePause /></template>
              <template #off><IconLucidePlay class="translate-x-0.5" /></template>
            </SIconSwap>
          </template>
        </SButton>
        <SButton
          type="primary"
          variant="text"
          circle
          :size="36"
          :icon-size="18"
          @click.stop="player.nextTrack()"
        >
          <template #icon><IconLucideSkipForward /></template>
        </SButton>
        <SButton
          type="primary"
          variant="text"
          circle
          :size="36"
          :icon-size="18"
          @click.stop="status.fullQueueOpen = true; status.isPlayerExpanded = true;"
        >
          <template #icon><IconLucideListMusic /></template>
        </SButton>
      </div>
    </div>
  </div>

  <!-- 桌面浮动模式 -->
  <div v-else-if="isFloating" class="relative flex items-center px-4 gap-4 min-w-0">
    <PlayerControls compact />
    <div class="flex flex-col flex-1 min-w-0 gap-1 pt-2 pb-1">
      <div class="flex items-center gap-2 min-w-0">
        <TrackInfo compact class="flex-1">
          <template #title-trailing>
            <div class="flex items-center shrink-0">
              <SButton
                class="-my-1"
                type="primary"
                variant="text"
                circle
                :size="24"
                :icon-size="16"
                @click="fav.toggle(media.track)"
              >
                <template #icon>
                  <SIconSwap :active="fav.isLiked(media.track)">
                    <template #on><IconFavorite /></template>
                    <template #off><IconFavoriteOutline /></template>
                  </SIconSwap>
                </template>
              </SButton>
              <SDropdownMenu
                v-if="media.track"
                :items="menuItems"
                side="top"
                align="start"
                @select="onMenuSelect"
              >
                <template #trigger>
                  <SButton
                    class="-my-1"
                    type="primary"
                    variant="text"
                    circle
                    :size="24"
                    :icon-size="16"
                  >
                    <template #icon><IconLucideMoreHorizontal /></template>
                  </SButton>
                </template>
              </SDropdownMenu>
            </div>
          </template>
        </TrackInfo>
        <PlayerTimeInfo compact />
      </div>
      <SSlider
        v-model="position"
        :min="0"
        :max="duration"
        :step="100"
        :track-height="3"
        :thumb-size="10"
        :always-show-thumb="false"
        :show-popover="showTooltip"
        @drag-end="onSeekDragEnd"
      >
        <template #popover="{ value }">{{ formatTooltip(value) }}</template>
      </SSlider>
    </div>
    <div class="shrink-0">
      <Toolbar />
    </div>
  </div>
  <!-- 默认模式 -->
  <div v-else class="relative h-full">
    <div class="absolute left-0 right-0 top-0 -translate-y-1/2 z-10">
      <SSlider
        v-model="position"
        :min="0"
        :max="duration"
        :step="100"
        :track-height="3"
        :thumb-size="12"
        :always-show-thumb="false"
        :show-popover="showTooltip"
        @drag-end="onSeekDragEnd"
      >
        <template #popover="{ value }">{{ formatTooltip(value) }}</template>
      </SSlider>
    </div>
    <div class="grid grid-cols-[1fr_auto_1fr] items-center h-full px-3 gap-3">
      <TrackInfo>
        <template #title-trailing>
          <div class="flex items-center shrink-0">
            <SButton
              class="-my-1"
              type="primary"
              variant="text"
              circle
              :size="28"
              :icon-size="18"
              @click="fav.toggle(media.track)"
            >
              <template #icon>
                <SIconSwap :active="fav.isLiked(media.track)">
                  <template #on><IconFavorite /></template>
                  <template #off><IconFavoriteOutline /></template>
                </SIconSwap>
              </template>
            </SButton>
            <SDropdownMenu
              v-if="media.track"
              :items="menuItems"
              side="top"
              align="start"
              @select="onMenuSelect"
            >
              <template #trigger>
                <SButton
                  class="-my-1"
                  type="primary"
                  variant="text"
                  circle
                  :size="28"
                  :icon-size="18"
                >
                  <template #icon><IconLucideMoreHorizontal /></template>
                </SButton>
              </template>
            </SDropdownMenu>
          </div>
        </template>
      </TrackInfo>
      <PlayerControls class="mx-15" />
      <div class="flex items-center justify-end gap-2 min-w-0">
        <PlayerTimeInfo />
        <Toolbar />
      </div>
    </div>
  </div>
  <PlaylistPickerDialog v-model:open="pickerOpen" :mode="pickerMode" :tracks="pickerTracks" />
</template>
