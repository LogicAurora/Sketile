<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  mdiChartTimelineVariant,
  mdiEyeOffOutline,
  mdiEyeOutline,
  mdiFileDocumentOutline,
  mdiFolderMultipleOutline,
  mdiHomeOutline,
  mdiOrbit,
} from '@mdi/js';

import { fetchNoteSetEntry, loadNoteSetEntries } from '../utils/noteSetStore';
import type { NoteSetEntry } from '../utils/noteSetStore';
import {
  commandPaletteShortcut,
  loadCommandPaletteShortcut,
  matchesCommandPaletteShortcut,
  OPEN_COMMAND_PALETTE_EVENT,
} from '../utils/commandPaletteShortcut';
import { loadRecentNotes } from '../utils/homeActivity';
import { externalNotes, loadWorkspaceState, workspaceDirectories } from '../utils/workspaceStore';
import { getErrorMessage } from '../utils/getErrorMessage';
import { showSnackbar } from '../utils/appSnackbar';
import { useOpenNote } from '../utils/useOpenNote';
import { fileOperations, noteFileLocationOf } from '../fileOperations';
import type { NoteSearchResult, WorkspaceLocation } from '../fileOperations/types';
import {
  searchIndexState,
  syncSearchIndex,
  updateSearchIndexProgress,
  type SearchIndexProgress,
} from '../utils/searchIndex';

const SEARCH_DEBOUNCE_MS = 180;

const router = useRouter();
const notes = ref<NoteSetEntry[]>([]);
const recentEntries = ref<NoteSetEntry[]>([]);
const isOpen = ref(false);
const searchQuery = ref('');
const searchResults = ref<NoteSearchResult[]>([]);
const previewedSearchKey = ref<string | null>(null);
const isSearchPending = ref(false);
const searchError = ref('');
const openNote = useOpenNote();
let unlistenProgress: (() => void) | undefined;
let isUnmounted = false;
let searchRequestId = 0;

const searchResultByKey = computed(
  (): Map<string, NoteSearchResult> =>
    new Map(searchResults.value.map((result, index) => [`search-result-${index}`, result])),
);

const searchItems = computed(() => {
  if (!searchQuery.value.trim()) return [];
  return [
    ...(isTauri() && searchIndexState.isSyncing && searchResults.value.length
      ? [{ type: 'subheader' as const, title: indexStatusLabel.value }]
      : []),
    ...searchResults.value.map((result, index) => ({
      title: result.noteTitle,
      subtitle: searchSubtitleOf(result),
      value: `search-result-${index}`,
      prependIcon: mdiFileDocumentOutline,
      onClick: () => void openSearchResult(result),
    })),
  ];
});

const searchSubtitleOf = (result: NoteSearchResult): string => {
  const fileName = result.location.kind === 'draft' ? '默认画布' : `${result.fileName}.skn`;
  const kind =
    result.entryKind === 'outline'
      ? result.outlinePath
      : result.entryKind === 'block'
        ? '内容块'
        : '笔记信息';
  return `${fileName} · ${kind}`;
};

function searchItemKeyOf(item: unknown): string | null {
  if (!item || typeof item !== 'object' || !('value' in item)) return null;
  if (typeof item.value !== 'string' || !searchResultByKey.value.has(item.value)) return null;
  return item.value;
}

function searchResultOf(item: unknown): NoteSearchResult | null {
  const key = searchItemKeyOf(item);
  return key ? (searchResultByKey.value.get(key) ?? null) : null;
}

function isPreviewedSearchItem(item: unknown): boolean {
  const key = searchItemKeyOf(item);
  return key !== null && key === previewedSearchKey.value;
}

function toggleSearchPreview(item: unknown): void {
  const key = searchItemKeyOf(item);
  if (!key) return;
  previewedSearchKey.value = previewedSearchKey.value === key ? null : key;
}

const noteKeyOf = (note: Pick<NoteSetEntry, 'fileName' | 'dir' | 'filePath' | 'draft'>): string =>
  `${note.draft ? 'draft' : ''}\u0000${note.filePath ?? ''}\u0000${note.dir ?? ''}\u0000${note.fileName}`;

const paletteItems = computed(() => {
  if (searchQuery.value.trim()) return searchItems.value;
  const updatedNotes = [...notes.value].sort((left, right) => right.updatedAt - left.updatedAt);
  const recentKeys = new Set(recentEntries.value.map(noteKeyOf));
  const toItem = (note: NoteSetEntry) => ({
    title: note.name,
    subtitle: `${note.draft ? '默认画布' : `${note.fileName}.skn`}${note.description ? ` · ${note.description}` : ''}`,
    prependIcon: mdiFileDocumentOutline,
    onClick: () => void openSelectedNote(note),
  });
  const toNavItem = (title: string, path: string, icon: string) => ({
    title,
    prependIcon: icon,
    onClick: () => {
      isOpen.value = false;
      void router.push(path);
    },
  });
  return [
    ...(isTauri()
      ? [
          {
            type: 'subheader' as const,
            title: indexStatusLabel.value,
          },
        ]
      : []),
    { type: 'subheader' as const, title: '导航' },
    toNavItem('回顾与统计', '/stats', mdiChartTimelineVariant),
    toNavItem('星图', '/star-map', mdiOrbit),
    toNavItem('工作区', '/workspaces', mdiFolderMultipleOutline),
    toNavItem('首页', '/home', mdiHomeOutline),
    { type: 'divider' as const },
    { type: 'subheader' as const, title: '最近打开' },
    ...recentEntries.value.map(toItem),
    { type: 'divider' as const },
    { type: 'subheader' as const, title: '所有文件' },
    ...updatedNotes.filter((note) => !recentKeys.has(noteKeyOf(note))).map(toItem),
  ];
});

const indexStatusLabel = computed(() => {
  if (searchIndexState.error) return `搜索索引失败：${searchIndexState.error}`;
  if (searchIndexState.isSyncing) {
    if (searchIndexState.phase === 'preparing') return '正在准备搜索索引…';
    const current = searchIndexState.completed + 1;
    const progress = `${Math.min(current, searchIndexState.total)}/${searchIndexState.total}`;
    return `正在同步搜索索引 ${progress}${searchIndexState.current ? ` · ${searchIndexState.current}` : ''}`;
  }
  if (searchIndexState.failed.length) {
    return `搜索索引有 ${searchIndexState.failed.length} 个文件同步失败`;
  }
  return `搜索索引已就绪 · 已更新 ${searchIndexState.indexed} 个文件`;
});

const searchNoDataText = computed(() => {
  if (!searchQuery.value.trim()) return '没有找到文件';
  if (searchError.value) return `搜索失败：${searchError.value}`;
  return isSearchPending.value ? '正在搜索…' : '没有找到匹配内容';
});

async function runSearch(query: string): Promise<void> {
  const requestId = ++searchRequestId;
  const needle = query.trim();
  if (!needle) {
    searchResults.value = [];
    searchError.value = '';
    isSearchPending.value = false;
    return;
  }
  isSearchPending.value = true;
  searchError.value = '';
  try {
    const results = await fileOperations.searchNotes(needle);
    if (requestId === searchRequestId) searchResults.value = results;
  } catch (error) {
    if (requestId === searchRequestId) searchError.value = getErrorMessage(error);
    console.warn('搜索笔记失败', error);
  } finally {
    if (requestId === searchRequestId) isSearchPending.value = false;
  }
}

async function openSearchResult(result: NoteSearchResult): Promise<void> {
  isOpen.value = false;
  try {
    await openNote(result.location, result.blockUuid ?? undefined);
  } catch (error) {
    showSnackbar(`打开失败：${getErrorMessage(error)}`, { color: 'error', timeout: 4000 });
  }
}

async function loadNotes(): Promise<void> {
  await loadWorkspaceState();
  const directories = [undefined, ...workspaceDirectories.value.map((directory) => directory.dir)];
  const workspaceEntries = await Promise.all(
    directories.map((directory) => loadNoteSetEntries(directory)),
  );
  const externalEntries = await Promise.all(
    externalNotes.value.map(async (record) => {
      try {
        return await fetchNoteSetEntry(record.localName ?? record.fileName, undefined, record.path);
      } catch (error) {
        console.warn(`最近打开的文件不可用：${record.fileName}`, error);
        return null;
      }
    }),
  );
  const recentRefs = loadRecentNotes();
  const recentLoaded = await Promise.all(
    recentRefs.map(async (record) => {
      try {
        return await fetchNoteSetEntry(record.fileName, record.dir, record.filePath, record.draft);
      } catch {
        return null;
      }
    }),
  );
  const entries = [...workspaceEntries.flat(), ...externalEntries, ...recentLoaded].filter(
    (note): note is NoteSetEntry => note !== null,
  );
  notes.value = [...new Map(entries.map((note) => [noteKeyOf(note), note])).values()];
  recentEntries.value = recentLoaded.filter((note): note is NoteSetEntry => note !== null);
  const workspaces: WorkspaceLocation[] = [
    { kind: 'default' },
    ...workspaceDirectories.value.map((directory) => ({
      kind: 'custom' as const,
      dir: directory.dir,
    })),
  ];
  const externalFiles = externalNotes.value.flatMap((note) => (note.path ? [note.path] : []));
  void syncSearchIndex({ workspaces, externalFiles })
    .then(() => {
      if (!isUnmounted) return runSearch(searchQuery.value);
    })
    .catch((error: unknown) => {
      showSnackbar(`搜索索引同步失败：${getErrorMessage(error)}`, {
        color: 'error',
        timeout: 4000,
      });
    });
}

async function openSelectedNote(note: NoteSetEntry): Promise<void> {
  isOpen.value = false;
  try {
    await openNote(
      noteFileLocationOf({
        fileName: note.fileName,
        ...(note.dir ? { dir: note.dir } : {}),
        ...(note.filePath ? { filePath: note.filePath } : {}),
        ...(note.draft ? { draft: true } : {}),
      }),
    );
    recentEntries.value = loadRecentNotes()
      .map((record) => notes.value.find((item) => noteKeyOf(item) === noteKeyOf(record)))
      .filter((item): item is NoteSetEntry => Boolean(item));
  } catch (error) {
    showSnackbar(`打开失败：${getErrorMessage(error)}`, { color: 'error', timeout: 4000 });
  }
}

function openPalette(): void {
  isOpen.value = true;
  void loadNotes().catch((error: unknown) => {
    showSnackbar(`命令面板文件列表刷新失败：${getErrorMessage(error)}`, {
      color: 'error',
      timeout: 4000,
    });
  });
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.repeat) return;
  const target = event.target;
  if (target instanceof Element && target.closest('[data-shortcut-capture]')) return;
  if (!matchesCommandPaletteShortcut(event)) return;
  event.preventDefault();
  event.stopPropagation();
  openPalette();
}

function handleOpenEvent(): void {
  openPalette();
}

watch(searchQuery, (query, _previous, onCleanup) => {
  previewedSearchKey.value = null;
  const timer = window.setTimeout(() => void runSearch(query), SEARCH_DEBOUNCE_MS);
  onCleanup(() => window.clearTimeout(timer));
});

onMounted(() => {
  window.addEventListener('keydown', handleKeydown, true);
  window.addEventListener(OPEN_COMMAND_PALETTE_EVENT, handleOpenEvent);
  void initializePalette().catch((error: unknown) => {
    showSnackbar(`命令面板初始化失败：${getErrorMessage(error)}`, {
      color: 'error',
      timeout: 4000,
    });
  });
});

onBeforeUnmount(() => {
  isUnmounted = true;
  searchRequestId += 1;
  window.removeEventListener('keydown', handleKeydown, true);
  window.removeEventListener(OPEN_COMMAND_PALETTE_EVENT, handleOpenEvent);
  unlistenProgress?.();
});

async function initializePalette(): Promise<void> {
  if (isTauri()) {
    const unlisten = await listen<SearchIndexProgress>('search-index-progress', (event) => {
      updateSearchIndexProgress(event.payload);
    });
    if (isUnmounted) unlisten();
    else unlistenProgress = unlisten;
  }
  await Promise.all([loadCommandPaletteShortcut(), loadNotes()]);
}
</script>

<template>
  <v-command-palette
    v-model="isOpen"
    v-model:search="searchQuery"
    :items="paletteItems"
    :placeholder="`搜索文件或其内容（${commandPaletteShortcut}）`"
    max-width="640"
    no-filter
    close-on-select
  >
    <template #item="{ item, props }">
      <v-list-item v-bind="props">
        <template #append>
          <v-btn
            v-if="searchResultOf(item)"
            :icon="isPreviewedSearchItem(item) ? mdiEyeOffOutline : mdiEyeOutline"
            :aria-label="isPreviewedSearchItem(item) ? '收起匹配内容预览' : '预览匹配内容'"
            size="small"
            variant="text"
            @click.stop="toggleSearchPreview(item)"
          />
        </template>
        <template #default>
          <div v-if="isPreviewedSearchItem(item)" class="quick-open-search-preview">
            <div class="text-caption text-medium-emphasis">匹配内容</div>
            <p class="quick-open-search-preview__text">{{ searchResultOf(item)?.snippet }}</p>
          </div>
        </template>
      </v-list-item>
    </template>
    <template #no-data>
      <div class="pa-4 text-caption text-medium-emphasis" role="status">
        <div>{{ searchNoDataText }}</div>
        <div v-if="searchIndexState.isSyncing">{{ indexStatusLabel }}</div>
      </div>
    </template>
  </v-command-palette>
</template>

<style scoped>
.quick-open-search-preview {
  display: grid;
  gap: 4px;
  margin-top: 8px;
  white-space: normal;
}

.quick-open-search-preview__text {
  margin: 0;
  overflow-wrap: anywhere;
}
</style>
