<script setup lang="ts">
import { useSettingsDialog } from "@/settings/useSettingsDialog";

const SettingsContent = defineAsyncComponent(
  () => import("@/components/settings/SettingsContent.vue"),
);

const dialog = useSettingsDialog();
const { open } = dialog;

const unsubscribe = window.api.system.onOpenSettings(({ category, highlight }) => {
  dialog.show(category, highlight);
});

onBeforeUnmount(() => unsubscribe());
</script>

<template>
  <SDialog
    v-model:open="open"
    :destroy-on-close="true"
    width="min(1024px, calc(100vw - 40px))"
    height="75vh"
  >
    <SettingsContent v-if="open" class="h-full" />
  </SDialog>
</template>
