<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { isTauri } from '@tauri-apps/api/core';
import { open as openNativeDialog } from '@tauri-apps/plugin-dialog';
import { error as logError } from '@tauri-apps/plugin-log';
import {
  mdiArrowRight,
  mdiChartTimelineVariant,
  mdiCompassOutline,
  mdiDotsVertical,
  mdiFileDocumentEditOutline,
  mdiFileDocumentOutline,
  mdiFilePlusOutline,
  mdiFolderMultipleOutline,
  mdiFormatListBulleted,
  mdiHistory,
  mdiNoteTextOutline,
  mdiUpload,
} from '@mdi/js';

import NewFileDialog from '../Controls/NewFileDialog.vue';
import { getErrorMessage } from '../utils/getErrorMessage';
import { createBlankNoteLocation } from '../utils/blankNote';
import { useOpenNote } from '../utils/useOpenNote';
import { useTourKit, TourKitLayer } from '../utils/tour-kit';
import { homeTourSteps } from '../utils/tour-kit/tours/homeTour';
import { loadRecentNotes } from '../utils/homeActivity';
import { fetchNoteSetEntry, type NoteSetEntry } from '../utils/noteSetStore';
import { loadWorkspaceState, rememberExternalNote } from '../utils/workspaceStore';
import { importLocalNoteSkn, noteFileLocationOf } from '../fileOperations';
import appIconUrl from '../../src-tauri/icons/source/app-icon.png';

const openNote = useOpenNote();
const tour = useTourKit({ steps: homeTourSteps });
const isErrorOpen = ref(false);
const errorMessage = ref('');
const isBusy = ref(false);
const recentEntries = ref<NoteSetEntry[]>([]);
const containerRef = ref<unknown>(null);
const drawerToggleRef = ref<unknown>(null);
const isGutterNeeded = ref(false);
const isCreateDialogOpen = ref(false);
const uploadInput = ref<HTMLInputElement | null>(null);
const isWebEnv = !isTauri();
const SKN_EXTENSION_PATTERN = /\.skn$/i;
const PATH_SEPARATORS = /[\\/]/;
let layoutObserver: ResizeObserver | null = null;

const recentKeyOf = (entry: NoteSetEntry): string =>
  `${entry.draft ? 'draft' : ''}\u0000${entry.filePath ?? ''}\u0000${entry.dir ?? ''}\u0000${entry.fileName}`;

function elementOf(target: unknown): HTMLElement | null {
  if (target instanceof HTMLElement) return target;
  const el = (target as { $el?: unknown } | null)?.$el;
  return el instanceof HTMLElement ? el : null;
}

const CONTENT_INSET = 16;

// 容器边框盒不随右内边距变化，用固定内边距还原内容右缘，避免测量结果反复切换
function measureGutter(): void {
  const container = elementOf(containerRef.value);
  const toggle = elementOf(drawerToggleRef.value);
  if (!container || !toggle) return;
  const contentRight = container.getBoundingClientRect().right - CONTENT_INSET;
  isGutterNeeded.value = contentRight > toggle.getBoundingClientRect().left;
}

async function runAction(action: () => Promise<void>): Promise<void> {
  if (isBusy.value) return;
  isBusy.value = true;
  errorMessage.value = '';
  try {
    await action();
  } catch (error) {
    errorMessage.value = getErrorMessage(error);
    isErrorOpen.value = true;
    if (isTauri()) await logError(`首页操作失败：${errorMessage.value}`);
  } finally {
    isBusy.value = false;
  }
}

async function continueDraft(): Promise<void> {
  await runAction(async () => {
    await openNote({ kind: 'draft' });
  });
}

async function createBlankNote(): Promise<void> {
  await runAction(async () => {
    const location = await createBlankNoteLocation();
    await openNote(location);
  });
}

function triggerUpload(): void {
  uploadInput.value?.click();
}

async function onUploadSelected(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  await runAction(async () => {
    const imported = await importLocalNoteSkn(file);
    const entry = await fetchNoteSetEntry(imported);
    await loadWorkspaceState();
    await rememberExternalNote({
      localName: imported,
      fileName: imported,
      name: entry.name,
      updatedAt: entry.updatedAt,
    });
    await openNote(noteFileLocationOf({ fileName: imported }));
  });
}

const fileNameOfPath = (path: string): string =>
  path.split(PATH_SEPARATORS).pop()?.replace(SKN_EXTENSION_PATTERN, '') ?? '未命名笔记';

async function openExternalFile(): Promise<void> {
  const selected = await openNativeDialog({
    multiple: false,
    directory: false,
    filters: [{ name: 'Sketile 笔记', extensions: ['skn'] }],
  });
  if (typeof selected !== 'string') return;
  const fileName = fileNameOfPath(selected);
  await runAction(async () => {
    const entry = await fetchNoteSetEntry(fileName, undefined, selected);
    await loadWorkspaceState();
    await rememberExternalNote({
      path: selected,
      fileName,
      name: entry.name,
      updatedAt: entry.updatedAt,
    });
    await openNote(noteFileLocationOf({ fileName, filePath: selected }));
  });
}

function onCreateDialogClosed(value: { status: boolean }): void {
  isCreateDialogOpen.value = value.status;
  if (!value.status) void loadRecentEntries();
}

async function loadRecentEntries(): Promise<void> {
  const records = loadRecentNotes();
  const entries = await Promise.all(
    records.map(async (record) => {
      try {
        return await fetchNoteSetEntry(record.fileName, record.dir, record.filePath, record.draft);
      } catch (error) {
        console.warn(`最近打开的笔记不可用：${record.fileName}`, error);
        return null;
      }
    }),
  );
  recentEntries.value = entries.filter((entry): entry is NoteSetEntry => entry !== null);
}

async function openRecentEntry(entry: NoteSetEntry): Promise<void> {
  await runAction(async () => {
    await openNote(
      noteFileLocationOf({
        fileName: entry.fileName,
        ...(entry.dir ? { dir: entry.dir } : {}),
        ...(entry.filePath ? { filePath: entry.filePath } : {}),
        ...(entry.draft ? { draft: true } : {}),
      }),
    );
  });
}

onMounted(() => {
  void loadRecentEntries();
  measureGutter();
  const container = elementOf(containerRef.value);
  const toggle = elementOf(drawerToggleRef.value);
  if (!container || !toggle) return;
  layoutObserver = new ResizeObserver(measureGutter);
  layoutObserver.observe(container);
  layoutObserver.observe(toggle);
  window.addEventListener('resize', measureGutter);
});

onBeforeUnmount(() => {
  layoutObserver?.disconnect();
  layoutObserver = null;
  window.removeEventListener('resize', measureGutter);
});

const organizeEntries = [
  {
    title: '便签集',
    subtitle: '筛选、排序与管理全部笔记',
    icon: mdiFormatListBulleted,
    to: '/set',
  },
  {
    title: '工作区',
    subtitle: '按目录组织笔记与查看最近活动',
    icon: mdiFolderMultipleOutline,
    to: '/workspaces',
  },
  {
    title: '回顾与统计',
    subtitle: '热力图、标签分布与创作趋势',
    icon: mdiChartTimelineVariant,
    to: '/stats',
  },
];
</script>

<template>
  <v-sheet class="home-page d-flex align-center justify-center" elevation="0">
    <v-snackbar v-model="isErrorOpen" color="error" timeout="4000" location="bottom">
      {{ errorMessage }}
    </v-snackbar>
    <v-container
      ref="containerRef"
      class="home-container"
      :class="{ 'home-container--gutter': isGutterNeeded }"
    >
      <v-row justify="center">
        <v-col cols="12">
          <header class="d-flex align-center justify-space-between mb-6">
            <div class="d-flex align-center ga-3">
              <v-avatar size="40" rounded="lg">
                <v-img :src="appIconUrl" alt="" />
              </v-avatar>
              <span class="text-h6 font-weight-medium">Sketile</span>
            </div>
            <v-menu location="bottom end">
              <template #activator="{ props }">
                <v-btn
                  v-bind="props"
                  variant="text"
                  :icon="mdiDotsVertical"
                  aria-label="更多"
                  data-tour="home-organize"
                />
              </template>
              <v-list density="comfortable" rounded="lg" min-width="240">
                <v-list-item
                  :prepend-icon="mdiCompassOutline"
                  title="引导"
                  rounded="lg"
                  @click="tour.start()"
                />
                <v-divider class="my-1" />
                <v-list-item
                  v-for="entry in organizeEntries"
                  :key="entry.to"
                  :to="entry.to"
                  :prepend-icon="entry.icon"
                  :title="entry.title"
                  :subtitle="entry.subtitle"
                  rounded="lg"
                />
              </v-list>
            </v-menu>
          </header>

          <v-row density="compact" data-tour="home-actions">
            <v-col cols="12">
              <v-card
                data-tour="home-continue"
                variant="flat"
                border
                rounded="lg"
                class="home-action-card"
                :loading="isBusy"
                @click="continueDraft"
              >
                <div class="d-flex align-center ga-4 pa-4">
                  <v-avatar color="primary" variant="tonal" rounded="lg" size="44">
                    <v-icon :icon="mdiNoteTextOutline" size="22" />
                  </v-avatar>
                  <div class="flex-grow-1">
                    <div class="text-subtitle-1 font-weight-medium">继续默认画布</div>
                    <div class="text-body-2 text-medium-emphasis">打开即用的本地草稿，自动保存</div>
                  </div>
                  <v-icon :icon="mdiArrowRight" />
                </div>
              </v-card>
            </v-col>
            <v-col cols="12">
              <v-split-btn
                data-tour="home-new"
                class="home-new-split"
                color="surface"
                variant="flat"
                border
                rounded="lg"
                :loading="isBusy"
                :disabled="isBusy"
                @click="createBlankNote"
              >
                <div class="d-flex align-center ga-4 home-new-split__body">
                  <v-avatar color="secondary" variant="tonal" rounded="lg" size="44">
                    <v-icon :icon="mdiFilePlusOutline" size="22" />
                  </v-avatar>
                  <div class="d-flex flex-column align-start">
                    <span class="text-subtitle-1 font-weight-medium">新建空白笔记</span>
                    <span class="text-body-2 text-medium-emphasis">
                      直接进入画布，标题与标签可在编辑时填写
                    </span>
                  </div>
                </div>
                <template #menu>
                  <v-list density="compact" min-width="200" rounded="lg">
                    <v-list-item
                      :prepend-icon="mdiFileDocumentEditOutline"
                      title="详细新建"
                      rounded="lg"
                      @click="isCreateDialogOpen = true"
                    />
                    <v-list-item
                      v-if="isWebEnv"
                      :prepend-icon="mdiUpload"
                      title="上传 .skn"
                      rounded="lg"
                      @click="triggerUpload"
                    />
                    <v-list-item
                      v-else
                      :prepend-icon="mdiFileDocumentOutline"
                      title="打开外部文件"
                      rounded="lg"
                      @click="openExternalFile"
                    />
                  </v-list>
                </template>
              </v-split-btn>
            </v-col>
          </v-row>
        </v-col>
      </v-row>
    </v-container>

    <v-sheet class="recent-drawer" color="surface" border rounded="lg" aria-label="最近打开">
      <div class="recent-drawer-panel">
        <v-list v-if="recentEntries.length" density="compact" class="pa-2">
          <v-list-item
            v-for="entry in recentEntries"
            :key="recentKeyOf(entry)"
            :title="entry.draft ? '默认画布' : entry.name || entry.fileName"
            :subtitle="entry.draft ? '自动保存的本地草稿' : `${entry.fileName}.skn`"
            rounded="lg"
            @click="openRecentEntry(entry)"
          />
        </v-list>
        <div v-else class="recent-drawer-empty text-body-2 text-medium-emphasis">
          还没有最近打开
        </div>
      </div>
      <div
        ref="drawerToggleRef"
        class="recent-drawer-toggle d-flex flex-column align-center ga-2 pa-3"
      >
        <v-icon :icon="mdiHistory" size="20" />
        <span class="recent-drawer-label">最近打开</span>
      </div>
    </v-sheet>
    <input ref="uploadInput" type="file" accept=".skn" class="d-none" @change="onUploadSelected" />
    <NewFileDialog :is-open="isCreateDialogOpen" @update:close="onCreateDialogClosed" />
    <TourKitLayer :tour="tour" />
  </v-sheet>
</template>

<style scoped>
.home-page {
  position: relative;
  min-height: 100%;
}

.home-container {
  max-width: 560px;
  margin: 0 auto;
  padding: 16px;
}

.home-container--gutter {
  padding-right: 56px;
}

.home-action-card {
  cursor: pointer;
  transition: background-color 160ms ease;
}

.home-action-card:hover {
  background-color: rgba(var(--v-theme-primary), 0.06);
}

.home-new-split {
  display: flex;
  width: 100%;
}

/* 与上方操作卡片同高：v-btn-group 默认按 size 压扁，这里让两段按钮一起撑满 */
.home-new-split :deep(.v-btn) {
  min-height: 76px;
}

.home-new-split :deep(.v-split-btn__action) {
  flex: 1 1 auto;
  justify-content: flex-start;
  padding-inline: 16px;
}

.home-new-split :deep(.v-split-btn__action .v-btn__content) {
  flex: 1 1 auto;
  justify-content: flex-start;
}

.home-new-split__body {
  text-align: start;
}

.home-new-split :deep(.v-split-btn__toggle) {
  padding-inline: 12px;
}

.recent-drawer {
  position: absolute;
  top: 50%;
  right: 0;
  z-index: 1;
  display: flex;
  align-items: stretch;
  max-height: 60vh;
  transform: translateY(-50%);
  border-right: none;
  border-radius: 8px 0 0 8px;
  overflow: hidden;
}

.recent-drawer-panel {
  width: 0;
  max-height: 0;
  opacity: 0;
  overflow-x: hidden;
  overflow-y: auto;
  overscroll-behavior: contain;
  transition:
    width 0.2s ease,
    max-height 0.2s ease,
    opacity 0.2s ease;
}

.recent-drawer:hover .recent-drawer-panel,
.recent-drawer:focus-within .recent-drawer-panel {
  width: min(280px, 70vw);
  max-height: 60vh;
  opacity: 1;
}

.recent-drawer-empty {
  padding: 20px;
  white-space: nowrap;
}

.recent-drawer-toggle {
  cursor: pointer;
}

.recent-drawer-label {
  writing-mode: vertical-rl;
  letter-spacing: 4px;
  font-size: 13px;
}
</style>
