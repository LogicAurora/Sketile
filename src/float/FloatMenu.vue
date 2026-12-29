<script setup lang="ts">
import { isTauri } from '@tauri-apps/api/core';
import { onMounted, onUnmounted } from 'vue';
import { emit } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { mdiCameraOutline, mdiCogOutline, mdiOpenInNew, mdiPower } from '@mdi/js';
import { showSnackbar } from '../utils/appSnackbar';
import AppSnackbarQueue from '../Controls/AppSnackbarQueue.vue';

type MenuAction = 'capture' | 'open-main' | 'settings' | 'exit';

const isBrowserPreview =
  !isTauri() && new URLSearchParams(window.location.search).get('preview') === '1';
let stopFocusListener: (() => void) | undefined;

const closeMenu = async () => {
  await getCurrentWindow().hide();
  await emit('float-menu-closed');
};

const selectAction = async (action: MenuAction) => {
  if (isBrowserPreview) {
    if (action === 'capture') {
      window.parent.postMessage({ type: 'float-menu-preview-capture' }, window.location.origin);
    } else {
      showSnackbar('桌面窗口操作仅在 Tauri 应用中可用', { color: 'error', timeout: 3500 });
    }
    return;
  }
  await emit('float-menu-action', action);
  await closeMenu();
};

onMounted(async () => {
  if (!isTauri()) return;
  stopFocusListener = await getCurrentWindow().onFocusChanged(({ payload }) => {
    if (!payload) void closeMenu();
  });
});

onUnmounted(() => stopFocusListener?.());
</script>

<template>
  <v-app class="float-menu-app">
    <v-card color="surface" elevation="2" rounded class="float-menu-card">
      <v-list color="surface" density="comfortable">
        <v-list-subheader>Sketile</v-list-subheader>
        <v-list-item
          :prepend-icon="mdiCameraOutline"
          title="截图并插入笔记"
          @click="selectAction('capture')"
        />
        <v-list-item
          :prepend-icon="mdiOpenInNew"
          title="打开 Sketile"
          @click="selectAction('open-main')"
        />
        <v-divider class="my-1" />
        <!-- 
          <v-list-item :prepend-icon="mdiMicrophoneOutline" title="会议记录" disabled />
        -->
        <v-list-item :prepend-icon="mdiCogOutline" title="设置" @click="selectAction('settings')" />
        <v-list-item :prepend-icon="mdiPower" title="退出整个应用" @click="selectAction('exit')" />
      </v-list>
    </v-card>
    <AppSnackbarQueue />
  </v-app>
</template>

<style>
html,
body,
#app,
.float-menu-app {
  width: 100%;
  height: 100%;
  margin: 0;
  overflow: hidden;
  background: transparent !important;
}

.float-menu-card {
  margin: 8px;
}
</style>
