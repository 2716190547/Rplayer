<script setup lang="ts">
import type { TrackSource } from "@shared/types/player";
import IconLucideListEnd from "~icons/lucide/list-end";
import IconLucideListPlus from "~icons/lucide/list-plus";
import IconLucideListMinus from "~icons/lucide/list-minus";
import IconLucideDownload from "~icons/lucide/download";
import IconLucideTrash2 from "~icons/lucide/trash-2";
import IconLucideArrowLeftRight from "~icons/lucide/arrow-left-right";
import IconLucideX from "~icons/lucide/x";
import IconLucideCloudOff from "~icons/lucide/cloud-off";

const props = withDefaults(
  defineProps<{
    showIndex?: boolean;
    isAllSelected: boolean;
    isPartial: boolean;
    selectedCount: number;
    source?: TrackSource;
    downloadEnabled?: boolean;
    canRemove?: boolean;
    canRemoveFromCloud?: boolean;
    collectionTypeLabel?: string;
  }>(),
  {
    showIndex: true,
    source: "local",
    downloadEnabled: false,
    canRemove: false,
    canRemoveFromCloud: false,
    collectionTypeLabel: "",
  },
);

const emit = defineEmits<{
  toggleSelectAll: [];
  invertSelection: [];
  addToQueue: [];
  batchDownload: [];
  openPicker: [];
  batchRemove: [];
  batchRemoveFromCloud: [];
  batchDelete: [];
  exit: [];
}>();

const { t } = useI18n();
</script>

<template>
  <div class="flex items-center gap-2 pl-3 pr-3 mx-3 h-10 text-sm">
    <div v-if="showIndex" class="w-8 shrink-0 flex items-center justify-center">
      <SCheckbox
        :checked="isAllSelected"
        :indeterminate="isPartial"
        size="small"
        @update:checked="emit('toggleSelectAll')"
        @click.stop
      />
    </div>
    <span class="text-on-surface-variant tabular-nums shrink-0">
      {{ t("songList.batch.selected", { count: selectedCount }) }}
    </span>
    <SDivider vertical />
    <SButton
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('invertSelection')"
    >
      <template #icon><IconLucideArrowLeftRight class="size-3.5" /></template>
      <span>{{ t("songList.batch.invert") }}</span>
    </SButton>
    <SButton
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('addToQueue')"
    >
      <template #icon><IconLucideListEnd class="size-3.5" /></template>
      <span>{{ t("songList.batch.addToQueue") }}</span>
    </SButton>
    <SButton
      v-if="source !== 'local' && downloadEnabled"
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('batchDownload')"
    >
      <template #icon><IconLucideDownload class="size-3.5" /></template>
      <span>{{ t("songList.batch.download") }}</span>
    </SButton>
    <SButton
      v-if="source === 'local' || source === 'netease'"
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('openPicker')"
    >
      <template #icon><IconLucideListPlus class="size-3.5" /></template>
      <span>{{ t("collection.addTo", { type: t("collection.playlist") }) }}</span>
    </SButton>
    <SButton
      v-if="canRemove"
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('batchRemove')"
    >
      <template #icon><IconLucideListMinus class="size-3.5" /></template>
      <span>
        {{ t("collection.removeFrom", { type: collectionTypeLabel }) }}
      </span>
    </SButton>
    <SButton
      v-if="canRemoveFromCloud"
      type="error"
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('batchRemoveFromCloud')"
    >
      <template #icon><IconLucideCloudOff class="size-3.5" /></template>
      <span>{{ t("cloud.removeAction") }}</span>
    </SButton>
    <SButton
      v-if="source === 'local'"
      type="error"
      variant="ghost"
      size="small"
      :disabled="selectedCount === 0"
      @click="emit('batchDelete')"
    >
      <template #icon><IconLucideTrash2 class="size-3.5" /></template>
      <span>{{ t("songList.context.deleteFile") }}</span>
    </SButton>
    <SDivider vertical />
    <SButton variant="ghost" size="small" @click="emit('exit')">
      <template #icon><IconLucideX class="size-3.5" /></template>
      <span>{{ t("songList.batch.exit") }}</span>
    </SButton>
  </div>
</template>
