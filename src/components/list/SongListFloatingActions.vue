<script setup lang="ts">
import IconLucideArrowUp from "~icons/lucide/arrow-up";
import IconLucideLocate from "~icons/lucide/locate";

withDefaults(
  defineProps<{
    canScrollTop: boolean;
    hasPlayingTrack: boolean;
    isBatchMode: boolean;
    isFloatingPlayerBar: boolean;
  }>(),
  {
    canScrollTop: false,
    hasPlayingTrack: false,
    isBatchMode: false,
    isFloatingPlayerBar: false,
  },
);

const emit = defineEmits<{
  scrollToTop: [];
  scrollToPlaying: [];
}>();
</script>

<template>
  <div
    class="absolute right-6 z-20 flex flex-col gap-3 transition-[bottom] duration-300"
    :class="isFloatingPlayerBar ? 'bottom-26' : 'bottom-5'"
  >
    <!-- 回到顶部 -->
    <Transition name="fade">
      <div
        v-if="canScrollTop && !isBatchMode"
        class="rounded-full bg-surface-panel backdrop-blur-2xl backdrop-saturate-150 shadow-lg border border-solid border-primary/10"
      >
        <SButton
          type="primary"
          variant="bordered"
          circle
          :size="40"
          @click="emit('scrollToTop')"
        >
          <template #icon>
            <IconLucideArrowUp class="size-4.5" />
          </template>
        </SButton>
      </div>
    </Transition>
    <!-- 定位歌曲 -->
    <Transition name="fade">
      <div
        v-if="hasPlayingTrack && !isBatchMode"
        class="rounded-full bg-surface-panel backdrop-blur-2xl backdrop-saturate-150 shadow-lg border border-solid border-primary/10"
      >
        <SButton
          type="primary"
          variant="bordered"
          circle
          :size="40"
          @click="emit('scrollToPlaying')"
        >
          <template #icon>
            <IconLucideLocate class="size-4.5" />
          </template>
        </SButton>
      </div>
    </Transition>
  </div>
</template>
