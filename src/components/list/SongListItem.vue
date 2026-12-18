<script setup lang="ts">
import type { Artist, Track } from "@shared/types/player";
import { formatTime } from "@/utils/time";
import { formatFileSize } from "@/utils/format";
import { isLosslessQuality, getQualityLabel } from "@/utils/quality";
import IconLucideMusic from "~icons/lucide/music";
import IconLucidePlay from "~icons/lucide/play";
import IconLucidePause from "~icons/lucide/pause";
import IconLucideCloud from "~icons/lucide/cloud";
import IconLucideLoader2 from "~icons/lucide/loader-2";
import IconFavorite from "~icons/material-symbols/favorite-rounded";
import IconFavoriteOutline from "~icons/material-symbols/favorite-outline-rounded";

const props = withDefaults(
  defineProps<{
    item: Track;
    index: number;
    playingId?: string;
    isPlaying?: boolean;
    isLoading?: boolean;
    showIndex?: boolean;
    showAlbum?: boolean;
    showDuration?: boolean;
    showSize?: boolean;
    isBatchMode?: boolean;
    isSelected?: boolean;
    isLiked?: boolean;
    showSubtitle?: boolean;
    hideQualityTag?: boolean;
    hideVipTag?: boolean;
  }>(),
  {
    playingId: undefined,
    isPlaying: false,
    isLoading: false,
    showIndex: true,
    showAlbum: true,
    showDuration: true,
    showSize: false,
    isBatchMode: false,
    isSelected: false,
    isLiked: false,
    showSubtitle: true,
    hideQualityTag: false,
    hideVipTag: false,
  },
);

const emit = defineEmits<{
  toggleSelect: [id: string];
  playNow: [item: Track];
  togglePlay: [];
  toggleLike: [item: Track];
  contextmenu: [event: MouseEvent, item: Track];
  goArtist: [item: Track, artist: Artist];
  goAlbum: [item: Track];
  dblclick: [item: Track, index: number];
}>();

const { t } = useI18n();

import { useMediaQuery } from "@vueuse/core";

const isMobile = useMediaQuery("(max-width: 768px)");

const handleClick = (): void => {
  if (props.isBatchMode) {
    emit("toggleSelect", props.item.id);
  } else if (isMobile.value) {
    emit("dblclick", props.item, props.index);
  }
};

const isAlbumLinkable = (item: Track): boolean => {
  if (!item.album?.name) return false;
  return item.source === "local" || !!item.album.id;
};

const isArtistLinkable = (item: Track, artist: Artist): boolean => {
  if (!artist.name) return false;
  return item.source === "local" || !!artist.id;
};
</script>

<template>
  <div class="px-2 md:px-3 pb-2 md:pb-3">
    <div
      data-song-item
      class="group flex items-center gap-2 md:gap-3 pl-2 md:pl-3 pr-3 md:pr-6 h-16 md:h-19 rounded-xl cursor-pointer border-2 border-solid transition-[background-color,border-color] duration-200"
      :class="
        isBatchMode
          ? isSelected
            ? 'bg-primary/10 border-primary/30'
            : 'bg-surface-panel border-primary/12 hover:border-primary/20 hover:bg-on-surface/5'
          : playingId === item.id
            ? 'bg-primary/16 border-primary/40'
            : 'bg-surface-panel border-primary/12 hover:border-primary/30 hover:bg-on-surface/8 active:bg-on-surface/12'
      "
      @click="handleClick"
      @dblclick="isBatchMode ? undefined : emit('dblclick', item, index)"
      @contextmenu="emit('contextmenu', $event, item)"
    >
      <!-- 序号 / 多选 -->
      <div
        v-if="showIndex"
        class="w-8 shrink-0 flex items-center justify-center relative"
        :class="
          isBatchMode
            ? ''
            : playingId === item.id
              ? 'text-primary'
              : 'text-on-surface-variant'
        "
        @click.stop="
          isBatchMode
            ? emit('toggleSelect', item.id)
            : isLoading
              ? undefined
              : playingId === item.id
                ? emit('togglePlay')
                : emit('playNow', item)
        "
      >
        <!-- 多选模式 -->
        <SCheckbox
          v-if="isBatchMode"
          :checked="isSelected"
          size="small"
          @update:checked="emit('toggleSelect', item.id)"
          @click.stop
        />
        <!-- 普通模式 -->
        <template v-else>
          <span
            v-if="playingId !== item.id"
            class="text-sm font-bold tabular-nums group-hover:opacity-0 transition-opacity duration-300"
          >
            {{ index + 1 }}
          </span>
          <IconLucideLoader2
            v-else-if="isLoading"
            class="size-5 animate-spin text-primary"
          />
          <IconLucideMusic
            v-else
            class="size-5 group-hover:opacity-0 transition-opacity duration-300"
          />
          <div
            v-if="!isLoading"
            class="absolute inset-0 flex items-center justify-center opacity-0 group-hover:opacity-100 transition-[opacity,transform] duration-300 group-hover:scale-100 scale-80 cursor-pointer"
          >
            <IconLucidePause
              v-if="playingId === item.id && isPlaying"
              class="size-5"
            />
            <IconLucidePlay v-else class="size-5" />
          </div>
        </template>
      </div>

      <!-- 信息：封面 + 标题 + 歌手 -->
      <div class="flex-1 min-w-0 flex items-center gap-3">
        <SImg :src="item.cover" class="size-12 rounded-lg shrink-0" />
        <div class="flex-1 min-w-0">
          <div class="flex items-baseline gap-1.5 min-w-0">
            <span
              class="min-w-0 truncate text-base font-medium"
              :class="playingId === item.id ? 'text-primary' : 'text-on-surface'"
            >
              {{ item.title }}
            </span>
            <IconLucideCloud
              v-if="item.cloud"
              class="size-3.5 shrink-0 self-center"
              :class="
                playingId === item.id ? 'text-primary/60' : 'text-on-surface-variant/60'
              "
            />
            <span
              v-if="item.comment && showSubtitle"
              class="flex-1 min-w-0 text-base truncate"
              :class="
                playingId === item.id ? 'text-primary/60' : 'text-on-surface-variant/60'
              "
            >
              ({{ item.comment }})
            </span>
          </div>
          <div
            class="text-sm mt-1 truncate flex items-center gap-1"
            :class="playingId === item.id ? 'text-primary/70' : 'text-on-surface-variant'"
          >
            <span
              v-if="item.quality && !hideQualityTag"
              class="shrink-0 px-1 rounded text-[10px] leading-[18px] font-bold border border-solid"
              :class="
                isLosslessQuality(item.quality)
                  ? 'text-amber-500 border-amber-500/40'
                  : 'text-on-surface-variant border-on-surface-variant/40'
              "
            >
              {{ getQualityLabel(item.quality) }}
            </span>
            <span
              v-if="item.fee === 1 && !hideVipTag"
              class="shrink-0 px-1 rounded text-[10px] leading-[18px] font-bold border border-solid text-red-400 border-red-400/40"
            >
              VIP
            </span>
            <span
              v-else-if="item.fee === 4 && !hideVipTag"
              class="shrink-0 px-1 rounded text-[10px] leading-[18px] font-bold border border-solid text-red-400 border-red-400/40"
            >
              EP
            </span>
            <span class="min-w-0 truncate">
              <template v-for="(artist, i) in item.artists" :key="artist.id ?? i">
                <span
                  class="transition-opacity"
                  :class="
                    isArtistLinkable(item, artist)
                      ? 'cursor-pointer hover:opacity-70'
                      : 'opacity-50'
                  "
                  @click.stop="emit('goArtist', item, artist)"
                >
                  {{ artist.name }}
                </span>
                <span v-if="i < item.artists.length - 1" class="mx-0.5 opacity-50">/</span>
              </template>
              <span v-if="!item.artists?.length" class="opacity-50">
                {{ t("playlist.unknownArtist") }}
              </span>
            </span>
          </div>
        </div>
      </div>

      <!-- 专辑 -->
      <div
        v-if="showAlbum"
        class="hidden md:block flex-1 min-w-0 truncate text-sm"
        :class="playingId === item.id ? 'text-primary/70' : 'text-on-surface'"
      >
        <span
          class="transition-opacity"
          :class="isAlbumLinkable(item) ? 'cursor-pointer hover:opacity-70' : 'opacity-50'"
          @click.stop="emit('goAlbum', item)"
        >
          {{ item.album?.name || t("collection.unknownAlbum") }}
        </span>
      </div>

      <!-- 红心：批量模式下隐藏，其余始终显示 -->
      <div
        v-if="!isBatchMode"
        class="w-7 shrink-0 flex items-center justify-center"
        @click.stop
      >
        <SButton
          type="primary"
          variant="text"
          circle
          :size="28"
          :icon-size="20"
          @click="emit('toggleLike', item)"
        >
          <template #icon>
            <SIconSwap :active="isLiked">
              <template #on><IconFavorite /></template>
              <template #off><IconFavoriteOutline /></template>
            </SIconSwap>
          </template>
        </SButton>
      </div>
      <div v-else class="w-7 shrink-0" />

      <!-- 时长 -->
      <div
        v-if="showDuration"
        class="w-16 shrink-0 text-center text-sm tabular-nums"
        :class="playingId === item.id ? 'text-primary/60' : 'text-on-surface-variant'"
      >
        {{ formatTime(item.duration) }}
      </div>

      <!-- 文件大小 -->
      <div
        v-if="showSize"
        class="w-16 shrink-0 text-center text-sm tabular-nums"
        :class="playingId === item.id ? 'text-primary/60' : 'text-on-surface-variant'"
      >
        {{ item.fileSize ? formatFileSize(item.fileSize) : "" }}
      </div>
    </div>
  </div>
</template>
