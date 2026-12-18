<script setup lang="ts">
import type { Artist, PlaybackContext, Track, TrackSource } from "@shared/types/player";
import type { CollectionType } from "@/types/collection";
import type { SortField } from "@/types/list";
import { useMediaStore } from "@/stores/media";
import { useStatusStore } from "@/stores/status";
import { useSettingsStore } from "@/stores/settings";
import { useTrackMenu } from "@/composables/useTrackMenu";
import { useMultiSelect } from "@/composables/useMultiSelect";
import { useDownload } from "@/composables/useDownload";
import { useFavorite } from "@/composables/useFavorite";
import { usePlaylistPicker } from "@/composables/usePlaylistPicker";
import { PLAYER_BAR_GAP } from "@/composables/useFloatingPlayerBar";
import { navigateToAlbum, navigateToArtist } from "@/utils/navigate";
import type { SVirtualListExposed } from "@/components/ui/SVirtualList.vue";
import * as player from "@/core/player";

import SongListItem from "./SongListItem.vue";
import SongListHeader from "./SongListHeader.vue";
import SongListBatchBar from "./SongListBatchBar.vue";
import SongListFloatingActions from "./SongListFloatingActions.vue";

const props = withDefaults(
  defineProps<{
    /** 歌曲列表数据 */
    items: Track[];
    /** 搜索关键词 */
    searchQuery?: string;
    /** 显示序号 */
    showIndex?: boolean;
    /** 显示专辑 */
    showAlbum?: boolean;
    /** 显示时长 */
    showDuration?: boolean;
    /** 显示文件大小 */
    showSize?: boolean;
    /** 是否启用排序交互 */
    enableSort?: boolean;
    /** 列表来源 */
    source?: TrackSource;
    /** 集合类型 */
    collectionType?: CollectionType;
    /** 集合 ID */
    collectionId?: string;
    /** 播放来源上下文 */
    playbackContext?: PlaybackContext;
    /** 是否有权从集合移除曲目 */
    canRemove?: boolean;
    /** 是否还能继续触底加载 */
    hasMore?: boolean;
    /** 触底加载中 */
    loadingMore?: boolean;
  }>(),
  {
    searchQuery: "",
    showIndex: true,
    showAlbum: true,
    showDuration: true,
    showSize: false,
    enableSort: false,
    source: "local",
    collectionType: undefined,
    collectionId: undefined,
    playbackContext: undefined,
    canRemove: true,
    hasMore: false,
    loadingMore: false,
  },
);

const { t } = useI18n();
const media = useMediaStore();
const status = useStatusStore();
const settings = useSettingsStore();
const fav = useFavorite();

/** 悬浮布局且播放栏可见时 */
const isFloatingPlayerBar = computed(
  () => settings.appearance.layoutMode === "floating" && !!media.track,
);

/** 排序器 默认使用 base 敏感度，忽略大小写 */
const textCollator = new Intl.Collator(undefined, {
  usage: "sort",
  sensitivity: "base",
  numeric: true,
});

/** 当前播放歌曲 ID */
const playingId = computed(() => media.track?.id);

/** 跳转到歌手页 */
const goArtist = (item: Track, artist: Artist): void => {
  if (!artist.name) return;
  navigateToArtist(artist.name, { source: item.source, artistId: artist.id });
};

/** 跳转到专辑页 */
const goAlbum = (item: Track): void => {
  if (!item.album?.name) return;
  navigateToAlbum(item.album?.name, { source: item.source, albumId: item.album?.id });
};

/** 排序字段 */
const { sortField, sortOrder } = storeToRefs(status);

/** 字段文案 key 映射 */
const sortFieldLabelKeyMap: Record<SortField, string> = {
  none: "songList.sort.default",
  title: "songList.sort.byTitle",
  artist: "songList.sort.byArtist",
  album: "songList.sort.byAlbum",
  path: "songList.sort.byPath",
  duration: "songList.sort.byDuration",
  size: "songList.sort.bySize",
  mtime: "songList.sort.byMtime",
  ctime: "songList.sort.byCtime",
  track: "songList.sort.byTrack",
};

/** 表头显示的当前排序文案 */
const sortTitleText = computed(() => {
  if (!props.enableSort) return t("songList.title");
  if (sortField.value === "none") return t("songList.title");
  const arrow = sortOrder.value === "asc" ? "↑" : "↓";
  return `${t("songList.title")}（ ${t(sortFieldLabelKeyMap[sortField.value])} ${arrow} ）`;
});

/** 根据搜索关键词过滤后的列表 */
const filteredItems = computed(() => {
  const query = props.searchQuery.trim().toLowerCase();
  if (!query) return props.items;
  return props.items.filter((track) => {
    const title = (track.title ?? "").toLowerCase();
    const artists = (track.artists ?? [])
      .map((artist) => (artist.name ?? "").toLowerCase())
      .join(" ");
    const album = track.album?.name?.toLowerCase() ?? "";
    return title.includes(query) || artists.includes(query) || album.includes(query);
  });
});

/** 排序后列表 */
const sortedItems = computed(() => {
  if (!props.enableSort || sortField.value === "none") return filteredItems.value;
  const result = [...filteredItems.value];
  const field = sortField.value;
  const direction = sortOrder.value === "asc" ? 1 : -1;

  const toArtistText = (track: Track): string => track.artists.map((a) => a.name).join(" / ");
  const toAlbumText = (track: Track): string => track.album?.name ?? "";
  const toPathText = (track: Track): string => track.path ?? "";

  const compare = (a: Track, b: Track): number => {
    let value = 0;
    if (field === "title") value = textCollator.compare(a.title, b.title);
    else if (field === "artist") value = textCollator.compare(toArtistText(a), toArtistText(b));
    else if (field === "album") value = textCollator.compare(toAlbumText(a), toAlbumText(b));
    else if (field === "path") value = textCollator.compare(toPathText(a), toPathText(b));
    else if (field === "duration") value = a.duration - b.duration;
    else if (field === "size") value = (a.fileSize ?? 0) - (b.fileSize ?? 0);
    else if (field === "mtime") value = (a.mtime ?? 0) - (b.mtime ?? 0);
    else if (field === "ctime") value = (a.ctime ?? 0) - (b.ctime ?? 0);
    else value = (a.track ?? 0) - (b.track ?? 0);
    if (value !== 0) return value * direction;
    const fallback = textCollator.compare(a.title, b.title);
    if (fallback !== 0) return fallback;
    return textCollator.compare(a.id, b.id);
  };

  result.sort(compare);
  return result;
});

/** 当前播放歌曲在过滤后列表中的索引 */
const playingIndex = computed(() => {
  if (!playingId.value) return -1;
  return sortedItems.value.findIndex((track) => track.id === playingId.value);
});

/** 虚拟列表引用 */
const virtualListRef = shallowRef<SVirtualListExposed | null>(null);

/** 定位到当前播放歌曲 */
const scrollToPlaying = (): void => {
  if (playingIndex.value >= 0) virtualListRef.value?.scrollToIndex(playingIndex.value);
};

/** 当前滚动位置 */
const scrollTop = ref(0);

/** 回顶按钮显示阈值 */
const canScrollTop = computed(() => scrollTop.value > 100);

const onScroll = (event: Event): void => {
  scrollTop.value = (event.target as HTMLElement).scrollTop;
  emit("scroll", event);
};

/** 批量操作 */
const batch = useMultiSelect(sortedItems, {
  source: computed(() => props.source),
  collectionType: computed(() => props.collectionType),
  collectionId: computed(() => props.collectionId),
  canRemove: computed(() => props.canRemove),
  playbackContext: computed(() => props.playbackContext),
  onChanged: (removedIds) => emit("change", removedIds),
});
const { deleteConfirmOpen, deleteDialogTitle, deleteDialogContent } = batch;

/** 添加到歌单相关 */
const {
  open: pickerOpen,
  tracks: pickerTracks,
  mode: pickerMode,
  openPicker,
} = usePlaylistPicker();

/** 标签编辑弹窗 */
const tagEditorOpen = ref(false);
const tagEditorTrack = shallowRef<Track | null>(null);

/** 下载 */
const { enqueue: enqueueDownload } = useDownload();

/** 右键菜单 */
const contextTrack = shallowRef<Track | undefined>();
const { items: contextMenuItems, handleSelect: onContextMenu } = useTrackMenu(contextTrack, {
  collectionType: props.collectionType,
  canRemove: props.canRemove,
  playbackContext: computed(() => props.playbackContext),
  onAddToPlaylist: (track) => openPicker([track]),
  onRemove: (track) => batch.requestDelete([track], "remove"),
  onDeleteFile: (track) => batch.requestDelete([track], "file"),
  onRemoveFromCloud: (track) => batch.requestDelete([track], "cloud"),
  onEditTags: (track) => {
    tagEditorTrack.value = track;
    tagEditorOpen.value = true;
  },
  onDownload: (track, quality) => void enqueueDownload(track, { quality }),
});

/** 仅当右键命中歌曲行时放行上下文菜单 */
const onListContextMenu = (event: MouseEvent): void => {
  const target = event.target as HTMLElement | null;
  if (!target?.closest("[data-song-item]")) {
    event.preventDefault();
    event.stopPropagation();
  }
};

const emit = defineEmits<{
  scroll: [event: Event];
  reachBottom: [];
  change: [removedIds: string[]];
}>();

onActivated(batch.exit);

defineExpose({
  /** 进入批量管理模式 */
  enterBatch: batch.enter,
});
</script>

<template>
  <div class="relative h-full" @contextmenu.capture="onListContextMenu">
    <SContextMenu :items="contextMenuItems" @select="onContextMenu">
      <template #header>
        <div v-if="contextTrack">
          <div class="flex items-center gap-1.5 px-1 py-1">
            <SImg :src="contextTrack.cover" class="size-9 rounded-md shrink-0" />
            <div class="flex-1 min-w-0">
              <div class="text-xs font-medium truncate">
                {{ contextTrack.title }}
              </div>
              <div class="text-[11px] text-on-surface-variant/60 truncate">
                {{ contextTrack.artists.map((a) => a.name).join(" / ") }}
              </div>
            </div>
          </div>
        </div>
      </template>

      <SVirtualList
        ref="virtualListRef"
        :items="sortedItems"
        :item-height="88"
        :padding-bottom="isFloatingPlayerBar ? PLAYER_BAR_GAP : 80"
        :get-item-key="(item: Track) => item.id"
        item-fixed
        height="100%"
        @scroll="onScroll"
        @reach-bottom="emit('reachBottom')"
      >
        <!-- 搜索无结果 -->
        <template #empty>
          <div
            v-if="searchQuery"
            class="flex flex-col items-center gap-2 text-on-surface-variant/40"
          >
            <IconLucideSearchX class="size-8" />
            <span class="text-sm">{{ t("songList.noResults") }}</span>
          </div>
        </template>

        <!-- 固定表头 -->
        <template #header>
          <!-- 可选信息行 -->
          <slot name="topInfo" />
          <!-- 补偿滚动条占据的边缘 -->
          <div class="pr-1.5">
            <!-- 批量模式栏 -->
            <SongListBatchBar
              v-if="batch.active.value"
              :show-index="showIndex"
              :is-all-selected="batch.isAllSelected.value"
              :is-partial="batch.isPartial.value"
              :selected-count="batch.selectedCount.value"
              :source="source"
              :download-enabled="settings.system.download.enabled"
              :can-remove="batch.canRemove.value"
              :can-remove-from-cloud="batch.canRemoveFromCloud.value"
              :collection-type-label="batch.collectionTypeLabel.value"
              @toggle-select-all="batch.toggleSelectAll"
              @invert-selection="batch.invertSelection"
              @add-to-queue="batch.addToQueue"
              @batch-download="batch.batchDownload"
              @open-picker="openPicker(batch.selectedItems.value)"
              @batch-remove="batch.batchRemove"
              @batch-remove-from-cloud="batch.batchRemoveFromCloud"
              @batch-delete="batch.batchDelete"
              @exit="batch.exit"
            />
            <!-- 普通表头 -->
            <SongListHeader
              v-else
              v-model:sort-field="sortField"
              v-model:sort-order="sortOrder"
              :show-index="showIndex"
              :show-album="showAlbum"
              :show-duration="showDuration"
              :show-size="showSize"
              :enable-sort="enableSort"
              :sort-title-text="sortTitleText"
            />
          </div>
        </template>

        <!-- 列表项 -->
        <template #default="{ item, index }: { item: Track; index: number }">
          <SongListItem
            :item="item"
            :index="index"
            :playing-id="playingId"
            :is-playing="status.isPlaying"
            :is-loading="status.trackLoading && playingId === item.id"
            :show-index="showIndex"
            :show-album="showAlbum"
            :show-duration="showDuration"
            :show-size="showSize"
            :is-batch-mode="batch.active.value"
            :is-selected="batch.selectedIds.value.has(item.id)"
            :is-liked="fav.isLiked(item)"
            :show-subtitle="settings.preset.showSubtitle"
            :hide-quality-tag="settings.preset.hideQualityTag"
            :hide-vip-tag="settings.preset.hideVipTag"
            @toggle-select="batch.toggle"
            @play-now="(track) => player.playNow(track, props.playbackContext)"
            @toggle-play="player.togglePlay"
            @toggle-like="fav.toggle"
            @contextmenu="(_, track) => (contextTrack = track)"
            @go-artist="goArtist"
            @go-album="goAlbum"
            @dblclick="() => player.playFrom(sortedItems, index, props.playbackContext)"
          />
        </template>

        <template #footer>
          <slot name="footer">
            <div
              v-if="sortedItems.length > 0 && loadingMore"
              class="py-3 flex items-center justify-center gap-2 text-sm text-on-surface-variant/50"
            >
              <SLoading class="size-3.5 text-primary/70 shrink-0" />
              <span>{{ t("common.loading") }}</span>
            </div>
            <div
              v-else-if="sortedItems.length > 0 && !hasMore"
              class="py-3 text-center text-sm text-on-surface-variant/40"
            >
              {{ t("common.noMore") }}
            </div>
          </slot>
        </template>
      </SVirtualList>
    </SContextMenu>

    <!-- 浮动操作按钮 -->
    <SongListFloatingActions
      :can-scroll-top="canScrollTop"
      :has-playing-track="playingIndex >= 0"
      :is-batch-mode="batch.active.value"
      :is-floating-player-bar="isFloatingPlayerBar"
      @scroll-to-top="virtualListRef?.scrollTo(0)"
      @scroll-to-playing="scrollToPlaying"
    />

    <!-- 删除确认弹窗 -->
    <SDialog v-model:open="deleteConfirmOpen" :title="deleteDialogTitle">
      <p class="text-sm text-on-surface-variant">{{ deleteDialogContent }}</p>
      <template #footer>
        <SButton variant="secondary" @click="batch.cancelDelete">{{ t("common.cancel") }}</SButton>
        <SButton type="error" @click="batch.confirmDelete">{{ t("common.confirm") }}</SButton>
      </template>
    </SDialog>

    <!-- 添加到歌单 -->
    <PlaylistPickerDialog v-model:open="pickerOpen" :mode="pickerMode" :tracks="pickerTracks" />

    <!-- 编辑元数据 -->
    <TagEditorDialog v-model:open="tagEditorOpen" :track="tagEditorTrack" />
  </div>
</template>
