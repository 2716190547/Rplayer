<script setup lang="ts">
import type { SortField } from "@/types/list";
import IconArrowUpDown from "~icons/lucide/arrow-up-down";
import IconArrowUpAz from "~icons/lucide/arrow-up-az";

const props = withDefaults(
  defineProps<{
    showIndex?: boolean;
    showAlbum?: boolean;
    showDuration?: boolean;
    showSize?: boolean;
    enableSort?: boolean;
    sortField: SortField;
    sortOrder: "asc" | "desc";
    sortTitleText: string;
  }>(),
  {
    showIndex: true,
    showAlbum: true,
    showDuration: true,
    showSize: false,
    enableSort: false,
  },
);

const emit = defineEmits<{
  "update:sortField": [field: SortField];
  "update:sortOrder": [order: "asc" | "desc"];
}>();

const { t } = useI18n();
</script>

<template>
  <div class="flex items-center gap-2 md:gap-3 pl-2 md:pl-3 pr-3 md:pr-6 mx-2 md:mx-3 h-10 text-sm text-on-surface-variant/60">
    <div v-if="showIndex" class="w-8 shrink-0 flex items-center justify-center">
      <span>#</span>
    </div>
    <div class="flex-1 min-w-0">
      <SPopover
        v-if="enableSort"
        :side-offset="6"
        trigger="click"
        side="bottom"
        align="start"
        block
      >
        <template #trigger>
          <div
            class="w-full h-full px-1.5 py-1 rounded-md cursor-pointer transition-colors hover:bg-on-surface/8 truncate"
          >
            {{ sortTitleText }}
          </div>
        </template>
        <div class="w-60 flex flex-col gap-3 text-sm">
          <div class="flex items-center gap-2 text-xs">
            <IconArrowUpDown class="size-3.5" />
            <span>{{ t("songList.sort.mode") }}</span>
          </div>
          <SRadioGroup
            :value="sortField"
            size="small"
            @update:value="emit('update:sortField', $event as SortField)"
          >
            <SRadio value="none" :label="t('songList.sort.default')" />
            <SRadio value="title" :label="t('songList.sort.byTitle')" />
            <SRadio value="artist" :label="t('songList.sort.byArtist')" />
            <SRadio value="album" :label="t('songList.sort.byAlbum')" />
            <SRadio value="path" :label="t('songList.sort.byPath')" />
            <SRadio value="duration" :label="t('songList.sort.byDuration')" />
            <SRadio value="size" :label="t('songList.sort.bySize')" />
            <SRadio value="mtime" :label="t('songList.sort.byMtime')" />
            <SRadio value="ctime" :label="t('songList.sort.byCtime')" />
            <SRadio value="track" :label="t('songList.sort.byTrack')" />
          </SRadioGroup>

          <div class="h-px bg-outline-variant/25" />

          <div class="flex items-center gap-2 text-xs">
            <IconArrowUpAz class="size-3.5" />
            <span>{{ t("songList.sort.order") }}</span>
          </div>
          <SRadioGroup
            :value="sortOrder"
            size="small"
            :disabled="sortField === 'none'"
            @update:value="emit('update:sortOrder', $event as 'asc' | 'desc')"
          >
            <SRadio value="asc" :label="t('songList.sort.asc')" />
            <SRadio value="desc" :label="t('songList.sort.desc')" />
          </SRadioGroup>
        </div>
      </SPopover>
      <div v-else class="w-full h-full px-1.5 py-1 truncate">
        {{ t("songList.title") }}
      </div>
    </div>
    <div v-if="showAlbum" class="hidden md:block flex-1 min-w-0 truncate">{{ t("songList.album") }}</div>
    <div class="w-7 shrink-0 text-center flex items-center justify-center">
      <span class="sr-only">{{ t("songList.actions") }}</span>
    </div>
    <div v-if="showDuration" class="w-16 shrink-0 text-center">
      {{ t("songList.duration") }}
    </div>
    <div v-if="showSize" class="w-16 shrink-0 text-center">{{ t("songList.size") }}</div>
  </div>
</template>
