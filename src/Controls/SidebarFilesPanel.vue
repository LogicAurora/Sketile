<template>
  <div class="sidebar-files">
    <v-tabs
      v-model="mode"
      class="sidebar-files__tabs"
      density="compact"
      :color="accent"
      :slider-color="accent"
      show-arrows="never"
    >
      <v-tab value="recent" class="text-caption">最近</v-tab>
      <v-tab value="tabs" class="text-caption">标签页</v-tab>
    </v-tabs>
    <div class="sidebar-files__list">
      <v-list v-if="items.length" :lines="false" density="compact" nav>
        <v-list-item
          v-for="item in items"
          :key="item.key"
          :title="item.title"
          :subtitle="item.subtitle"
          :prepend-icon="item.icon"
          :active="item.isActive"
          :color="accent"
          :base-color="isSelectionMode ? undefined : accent"
          class="sidebar-files__item"
          @click="openItem(item)"
        />
      </v-list>
      <p v-else class="sidebar-files__empty text-caption px-4 py-2">
        {{ mode === 'recent' ? '还没有最近打开' : '还没有打开的标签页' }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { isTauri } from '@tauri-apps/api/core';
import { error as logError } from '@tauri-apps/plugin-log';
import { mdiHistory, mdiNoteTextOutline } from '@mdi/js';

import { showSnackbar } from '../utils/appSnackbar';
import { getErrorMessage } from '../utils/getErrorMessage';
import {
  OPEN_EDITOR_NOTE_EVENT,
  activeTabKey,
  editorTabKeyOf,
  editorTabs,
  type OpenEditorNoteDetail,
} from '../utils/editorTabs';
import type { EditorNoteRef } from '../utils/editorRoute';
import { loadRecentNotes, type RecentNote } from '../utils/homeActivity';
import { noteFileLocationOf } from '../fileOperations';
import { useOpenNote } from '../utils/useOpenNote';

interface SidebarFileItem {
  key: string;
  title: string;
  subtitle?: string;
  icon: string;
  note: EditorNoteRef;
  isActive: boolean;
}

const props = defineProps<{ isWide: boolean; isSelectionMode?: boolean }>();

const route = useRoute();
const openNote = useOpenNote();
const mode = ref<'recent' | 'tabs'>('recent');
const recentNotes = ref<RecentNote[]>([]);

// 离开编辑器后 activeTabKey 仍留着上次的标签，只有停在编辑页才算「当前」
const isEditorRoute = computed(() => route.name === 'editor');
// 宽屏侧边栏底色是 primary，文字与选中态要切成白；多选态换成 surface-variant 则回退主题色
const accent = computed(() => {
  if (props.isSelectionMode) return 'primary';
  return props.isWide ? 'white' : 'primary';
});
const items = computed<SidebarFileItem[]>(() => {
  if (mode.value === 'tabs') {
    return editorTabs.value.map((tab) => {
      const isActive = isEditorRoute.value && tab.key === activeTabKey.value;
      return {
        key: tab.key,
        title: tab.title,
        subtitle: isActive ? '当前标签' : undefined,
        icon: mdiNoteTextOutline,
        note: {
          fileName: tab.fileName,
          dir: tab.dir,
          filePath: tab.filePath,
          draft: tab.draft,
        },
        isActive,
      };
    });
  }
  return recentNotes.value.map((entry) => {
    const note: EditorNoteRef = {
      fileName: entry.fileName,
      dir: entry.dir,
      filePath: entry.filePath,
      draft: entry.draft,
    };
    const key = editorTabKeyOf(note);
    return {
      key,
      title: entry.draft ? '默认画布' : entry.fileName,
      subtitle: entry.draft ? '自动保存的本地草稿' : undefined,
      icon: mdiHistory,
      note,
      isActive: isEditorRoute.value && key === activeTabKey.value,
    };
  });
});

function refreshRecent(): void {
  recentNotes.value = loadRecentNotes();
}

async function openItem(item: SidebarFileItem): Promise<void> {
  if (isEditorRoute.value) {
    if (item.isActive) return;
    window.dispatchEvent(
      new CustomEvent<OpenEditorNoteDetail>(OPEN_EDITOR_NOTE_EVENT, {
        detail: { note: item.note },
      }),
    );
    return;
  }
  try {
    await openNote(noteFileLocationOf(item.note));
    refreshRecent();
  } catch (error) {
    const message = getErrorMessage(error);
    showSnackbar(`打开失败：${message}`);
    if (isTauri()) void logError(`侧边栏打开笔记失败：${message}`);
  }
}

watch(() => route.fullPath, refreshRecent);
watch(activeTabKey, refreshRecent);
onMounted(refreshRecent);
</script>

<style scoped>
.sidebar-files {
  display: flex;
  min-height: 0;
  flex: 1 1 auto;
  flex-direction: column;
}

.sidebar-files__tabs {
  flex: none;
  height: 36px;
}

.sidebar-files__list {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  scrollbar-width: thin;
}

.sidebar-files__empty {
  opacity: 0.72;
}

.sidebar-files__item :deep(.v-list-item-subtitle) {
  opacity: 0.72;
}
</style>
