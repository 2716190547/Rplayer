<script setup lang="ts">
import defaultFallback from "@/assets/images/song.jpg";

export interface SImgProps {
  /** 图片地址 */
  src?: string;
  /** 占位图地址 */
  fallback?: string;
  /** alt 文字 */
  alt?: string;
}

const props = withDefaults(defineProps<SImgProps>(), {
  fallback: defaultFallback,
  alt: "",
});

const emit = defineEmits<{
  load: [el: HTMLImageElement];
}>();

const isLoaded = ref(false);
const imgRef = ref<HTMLImageElement | null>(null);

/**
 * 确保图片地址使用 HTTPS 协议，避免在 macOS WebKit 中触发 ATS (App Transport Security) 拦截
 */
const resolvedSrc = computed(() => {
  if (!props.src || typeof props.src !== "string") return "";
  const trimmed = props.src.trim();
  if (trimmed.startsWith("http://")) {
    return "https://" + trimmed.slice(7);
  }
  return trimmed;
});

const onLoad = (e: Event) => {
  const target = e.target as HTMLImageElement;
  target.style.opacity = "1";
  isLoaded.value = true;
  emit("load", target);
};

const checkComplete = () => {
  if (imgRef.value && imgRef.value.complete && imgRef.value.naturalWidth > 0) {
    isLoaded.value = true;
  }
};

watch(
  () => resolvedSrc.value,
  () => {
    isLoaded.value = false;
    nextTick(checkComplete);
  },
);

onMounted(() => {
  checkComplete();
});
</script>

<template>
  <div class="relative isolate overflow-hidden">
    <!-- 占位图：封面加载中或无封面时在底层显示 -->
    <Transition name="fade">
      <img
        v-if="!isLoaded"
        :src="fallback"
        :alt="alt"
        class="absolute inset-0 size-full object-cover z-0 pointer-events-none"
      />
    </Transition>
    <img
      v-if="resolvedSrc"
      :key="resolvedSrc"
      ref="imgRef"
      :src="resolvedSrc"
      :alt="alt"
      loading="lazy"
      decoding="async"
      class="relative z-1 size-full object-cover transition-opacity duration-200"
      :class="isLoaded ? 'opacity-100' : 'opacity-0'"
      referrerpolicy="no-referrer"
      @load="onLoad"
      @error="isLoaded = false"
    />
  </div>
</template>
