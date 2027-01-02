import { reactive } from 'vue';
import { invoke, isTauri } from '@tauri-apps/api/core';

import type { WorkspaceLocation } from '../fileOperations/types';

export interface SearchIndexProgress {
  phase: 'preparing' | 'indexing' | 'complete';
  completed: number;
  total: number;
  current: string | null;
}

interface SearchIndexSyncReport {
  indexed: number;
  skipped: number;
  failed: string[];
}

interface SearchIndexRequest {
  workspaces: WorkspaceLocation[];
  externalFiles: string[];
}

export const searchIndexState = reactive({
  phase: 'idle' as SearchIndexProgress['phase'] | 'idle',
  isSyncing: false,
  completed: 0,
  total: 0,
  current: null as string | null,
  indexed: 0,
  skipped: 0,
  failed: [] as string[],
  error: '',
});

let syncPromise: Promise<SearchIndexSyncReport> | null = null;

export const updateSearchIndexProgress = (progress: SearchIndexProgress): void => {
  searchIndexState.phase = progress.phase;
  searchIndexState.completed = progress.completed;
  searchIndexState.total = progress.total;
  searchIndexState.current = progress.current;
};

export const syncSearchIndex = (
  request: SearchIndexRequest,
): Promise<SearchIndexSyncReport | null> => {
  if (!isTauri()) return Promise.resolve(null);
  if (syncPromise) return syncPromise;

  searchIndexState.isSyncing = true;
  searchIndexState.phase = 'preparing';
  searchIndexState.completed = 0;
  searchIndexState.total = 0;
  searchIndexState.current = null;
  searchIndexState.error = '';
  syncPromise = invoke<SearchIndexSyncReport>('sync_search_index', { request })
    .then((report) => {
      searchIndexState.indexed = report.indexed;
      searchIndexState.skipped = report.skipped;
      searchIndexState.failed = report.failed;
      searchIndexState.phase = 'complete';
      return report;
    })
    .catch((error: unknown) => {
      searchIndexState.error = error instanceof Error ? error.message : String(error);
      throw error;
    })
    .finally(() => {
      searchIndexState.isSyncing = false;
      syncPromise = null;
    });
  return syncPromise;
};
