<script setup lang="ts">
import { useStatusStore } from "@/stores/status";
import { useMediaStore } from "@/stores/media";
import { useSettingsStore } from "@/stores/settings";
import { useSettingsDialog } from "@/settings/useSettingsDialog";
import { useUpdateStore } from "@/stores/update";
import { useOrpheusProtocol } from "@/composables/useOrpheusProtocol";
import { useMediaQuery } from "@vueuse/core";
import SDrawer from "@/components/ui/SDrawer.vue";

const FullPlayer = defineAsyncComponent(() => import("@/components/player/FullPlayer/index.vue"));
const SettingsDialog = defineAsyncComponent(() => import("@/components/settings/SettingsDialog.vue"));
const UpdateDialog = defineAsyncComponent(() => import("@/components/modals/UpdateDialog.vue"));
const MusicCommentsDialog = defineAsyncComponent(() => import("@/components/modals/MusicCommentsDialog.vue"));

const route = useRoute();
const status = useStatusStore();
const settings = useSettingsStore();
const settingsDialog = useSettingsDialog();
const update = useUpdateStore();

const isMobile = useMediaQuery("(max-width: 768px)");
const mobileDrawerOpen = ref(false);

watch(
  () => route.path,
  () => {
    mobileDrawerOpen.value = false;
  },
);

// 接入 orpheus 协议唤起
useOrpheusProtocol();

/** 有歌曲信息时显示播放栏 */
const showPlayerBar = computed(() => !!useMediaStore().track);
const { isPlayerExpanded } = storeToRefs(status);
const { appearance } = settings;

/** 路由切换动效 */
const routeTransitionName = computed(() => {
  const transition = appearance.routeTransition;
  return transition === "none" ? "" : `route-${transition}`;
});

/** 路由 key */
const routeKey = computed(() => {
  const hasParam = route.matched.some((m) => m.path.includes(":"));
  return hasParam ? route.path : (route.matched[1]?.path ?? route.path);
});

/** 侧边栏样式 */
const sidebarClass = computed(() => {
  const classes: string[] = [];
  if (appearance.layoutMode === "floating") {
    classes.push("ml-3 mt-3 mb-3 rounded-xl border border-solid border-primary/10");
  } else {
    classes.push("border-r border-r-solid border-r-primary/10");
    if (showPlayerBar.value && appearance.layoutMode === "default") classes.push("mb-20");
  }
  return classes.join(" ");
});

/** 主界面底部边距 */
const mainMarginClass = computed(() => {
  if (isMobile.value) {
    return "";
  }
  return showPlayerBar.value && appearance.layoutMode !== "floating" ? "mb-20" : "";
});

/** 外层播放条样式 */
const playerBarWrapperClass = computed(() => {
  const base = "fixed bottom-0 z-50 transition-[left,right,padding] duration-300 pointer-events-none";
  if (isMobile.value) {
    return `${base} left-0 right-0 px-2 pb-[calc(env(safe-area-inset-bottom,0px)+0.5rem)]`;
  }
  const collapsed = appearance.sidebarCollapsed;
  switch (appearance.layoutMode) {
    case "sidebar-full":
      return `${base} ${collapsed ? "left-16" : "left-60"} right-0`;
    case "floating":
      return `${base} ${collapsed ? "left-[76px]" : "left-[252px]"} right-0 px-4 pb-6`;
    default:
      return `${base} left-0 right-0`;
  }
});

/** 内层播放条样式 */
const playerBarInnerClass = computed(() => {
  // 禁用底部播放栏交互
  const base = isPlayerExpanded.value ? "pointer-events-none" : "pointer-events-auto";
  if (isMobile.value) {
    return `${base} h-15 bg-surface-panel/95 backdrop-blur-xl border border-solid border-primary/10 rounded-2xl shadow-xl transition-colors duration-300 overflow-hidden`;
  }
  switch (appearance.layoutMode) {
    case "floating":
      return `${base} mx-auto max-w-4xl dock-panel rounded-full transition-[background-color,border-color,box-shadow] duration-300`;
    default:
      return `${base} h-20 bg-surface-panel border-t border-t-solid border-t-primary/10 transition-colors duration-300`;
  }
});
</script>

<template>
  <!-- 主界面 -->
  <div
    class="h-full min-h-dvh flex bg-app text-on-surface md:rounded-xl overflow-hidden transition-[transform,opacity] duration-500 ease-[cubic-bezier(0.7,0,0.3,1)] origin-center"
    :class="isPlayerExpanded ? 'scale-95 opacity-0 pointer-events-none' : ''"
  >
    <!-- 桌面侧边栏 -->
    <aside
      class="hidden md:block shrink-0 bg-surface-panel overflow-y-auto z-10 transition-[width,margin] duration-300"
      :class="[appearance.sidebarCollapsed ? 'w-16' : 'w-60', sidebarClass]"
    >
      <SideBar />
    </aside>

    <!-- 移动端侧边抽屉 -->
    <SDrawer
      v-model:open="mobileDrawerOpen"
      side="left"
      width="280px"
      title="导航菜单"
    >
      <div class="h-full pt-2">
        <SideBar />
      </div>
    </SDrawer>

    <!-- 右侧主区域 -->
    <div class="flex-1 flex flex-col min-w-0" :class="mainMarginClass">
      <!-- iOS 顶部安全区占位 (避开灵动岛和状态栏) -->
      <div class="shrink-0 w-full h-[env(safe-area-inset-top,0px)]" />

      <!-- 顶部导航 -->
      <header class="h-14 md:h-16 shrink-0 flex items-center px-3">
        <NavHeader @toggle-drawer="mobileDrawerOpen = !mobileDrawerOpen" />
      </header>

      <!-- 主内容区 -->
      <main class="flex-1 overflow-y-auto overflow-x-hidden">
        <RouterView v-slot="{ Component }">
          <Transition :name="routeTransitionName" mode="out-in">
            <component :is="Component" :key="routeKey" />
          </Transition>
        </RouterView>
      </main>
    </div>
  </div>

  <!-- 底部播放栏 -->
  <Transition
    enter-active-class="transition-transform duration-300 ease-out"
    leave-active-class="transition-transform duration-300 ease-in"
    enter-from-class="translate-y-full"
    leave-to-class="translate-y-full"
  >
    <div v-if="showPlayerBar" :class="playerBarWrapperClass">
      <footer :class="playerBarInnerClass">
        <PlayerBar />
      </footer>
    </div>
  </Transition>

  <!-- Toast -->
  <SToast :max="1" />
  <!-- 性能监视器 -->
  <SPerformanceMonitor v-if="appearance.showPerformanceMonitor" />
  <!-- Dialog -->
  <SDialogProvider />
  <!-- 全屏播放器 -->
  <FullPlayer />
  <!-- 全局设置 -->
  <SettingsDialog v-if="settingsDialog.open.value" />
  <!-- 更新弹窗 -->
  <UpdateDialog v-if="update.dialogOpen" />
  <!-- 评论弹窗 -->
  <MusicCommentsDialog v-if="status.commentsOpen" />
</template>
