<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useTheme } from 'vuetify';
import { use } from 'echarts/core';
import { GraphChart } from 'echarts/charts';
import { TooltipComponent } from 'echarts/components';
import { CanvasRenderer } from 'echarts/renderers';
import VChart from 'vue-echarts';
import { mdiAlertCircleOutline, mdiMagnify, mdiOrbit, mdiOpenInNew, mdiRefresh } from '@mdi/js';
import { isTauri } from '@tauri-apps/api/core';

import { fileOperations, noteFileLocationOf } from '../fileOperations';
import type {
  NoteFileLocation,
  NoteGraph,
  NoteGraphEdge,
  NoteGraphNode,
  WorkspaceLocation,
} from '../fileOperations/types';
import { fetchNoteSetEntry, loadNoteSetEntries, type NoteSetEntry } from '../utils/noteSetStore';
import { getErrorMessage } from '../utils/getErrorMessage';
import { showSnackbar } from '../utils/appSnackbar';
import { useOpenNote } from '../utils/useOpenNote';
import { externalNotes, loadWorkspaceState, workspaceDirectories } from '../utils/workspaceStore';
import { searchIndexState, syncSearchIndex } from '../utils/searchIndex';

use([GraphChart, TooltipComponent, CanvasRenderer]);

interface NoteGraphNeighbor {
  node: NoteGraphNode;
  direction: string;
  mentionCount: number;
}

interface GraphEvent {
  dataType?: string;
  data?: unknown;
}

const theme = useTheme();
const openNote = useOpenNote();
const graph = ref<NoteGraph | null>(null);
const selectedNodeId = ref('');
const filterText = ref('');
const isLoading = ref(false);
const errorText = ref('');

const noteById = computed(() => new Map(graph.value?.nodes.map((node) => [node.id, node]) ?? []));
const visibleNodes = computed(() => {
  const needle = filterText.value.trim().toLocaleLowerCase();
  if (!needle) return graph.value?.nodes ?? [];
  return (graph.value?.nodes ?? []).filter((node) =>
    `${node.title} ${node.fileName}`.toLocaleLowerCase().includes(needle),
  );
});
const visibleNodeIds = computed(() => new Set(visibleNodes.value.map((node) => node.id)));
const visibleEdges = computed(() =>
  (graph.value?.edges ?? []).filter(
    (edge) => visibleNodeIds.value.has(edge.source) && visibleNodeIds.value.has(edge.target),
  ),
);
const selectedNode = computed(
  () => visibleNodes.value.find((node) => node.id === selectedNodeId.value) ?? null,
);
const selectedNeighbors = computed(() => neighborsOf(selectedNode.value, visibleEdges.value));
const chartColors = computed(() => theme.current.value.colors);

const graphOption = computed(() => {
  const degreeById = new Map<string, number>();
  for (const edge of visibleEdges.value) {
    degreeById.set(edge.source, (degreeById.get(edge.source) ?? 0) + edge.mentionCount);
    degreeById.set(edge.target, (degreeById.get(edge.target) ?? 0) + edge.mentionCount);
  }
  return {
    animationDuration: 600,
    tooltip: { trigger: 'item', formatter: formatGraphTooltip },
    series: [
      {
        type: 'graph',
        layout: 'force',
        data: visibleNodes.value.map((node) => {
          const degree = degreeById.get(node.id) ?? 0;
          return {
            id: node.id,
            name: node.title,
            value: degree,
            symbolSize: Math.min(40, 16 + Math.sqrt(degree) * 7),
            itemStyle: {
              color:
                node.id === selectedNodeId.value
                  ? chartColors.value.secondary
                  : degree
                    ? chartColors.value.primary
                    : chartColors.value['surface-variant'],
            },
          };
        }),
        links: visibleEdges.value.map((edge) => ({
          source: edge.source,
          target: edge.target,
          mentionCount: edge.mentionCount,
          value: edge.mentionCount,
          lineStyle: { width: Math.min(5, 2 + Math.log2(edge.mentionCount)) },
        })),
        roam: true,
        draggable: true,
        edgeSymbol: ['none', 'arrow'],
        edgeSymbolSize: 9,
        label: {
          show: visibleNodes.value.length <= 80,
          position: 'right',
          color: chartColors.value['on-surface'],
          textBorderColor: chartColors.value.surface,
          textBorderWidth: 3,
        },
        lineStyle: {
          color: chartColors.value.primary,
          opacity: 0.72,
          width: 2,
          curveness: 0.16,
        },
        emphasis: {
          focus: 'adjacency',
          label: { show: true },
          lineStyle: { opacity: 1, width: 3 },
        },
        force: { repulsion: 260, edgeLength: 140, gravity: 0.08 },
        scaleLimit: { min: 0.4, max: 3 },
      },
    ],
  };
});

function neighborsOf(node: NoteGraphNode | null, edges: NoteGraphEdge[]): NoteGraphNeighbor[] {
  if (!node) return [];
  return edges.flatMap((edge) => {
    const targetId =
      edge.source === node.id ? edge.target : edge.target === node.id ? edge.source : '';
    const neighbor = noteById.value.get(targetId);
    if (!neighbor) return [];
    return [
      {
        node: neighbor,
        direction: edge.source === node.id ? '提及' : '被提及',
        mentionCount: edge.mentionCount,
      },
    ];
  });
}

async function loadGraphLocations(): Promise<{
  locations: NoteFileLocation[];
  workspaces: WorkspaceLocation[];
  externalFiles: string[];
}> {
  await loadWorkspaceState();
  const [workspaceEntries, externalEntries] = await Promise.all([
    loadWorkspaceEntries(),
    loadExternalEntries(),
  ]);
  const entries = [
    ...workspaceEntries,
    ...externalEntries.filter((entry): entry is NoteSetEntry => entry !== null),
  ];
  const locations = [
    ...new Map(
      entries.map((entry) => {
        const location = noteFileLocationOf(entry);
        return [JSON.stringify(location), location];
      }),
    ).values(),
  ];
  return { locations, workspaces: searchWorkspaces(), externalFiles: externalFilePaths() };
}

async function loadWorkspaceEntries(): Promise<NoteSetEntry[]> {
  const directories = isTauri()
    ? [undefined, ...workspaceDirectories.value.map((directory) => directory.dir)]
    : [undefined];
  const groups = await Promise.all(
    directories.map((directory) => loadNoteSetEntries(directory, true)),
  );
  return groups.flat();
}

async function loadExternalEntries(): Promise<(NoteSetEntry | null)[]> {
  return Promise.all(
    externalNotes.value.map(async (record) => {
      try {
        return await fetchNoteSetEntry(record.localName ?? record.fileName, undefined, record.path);
      } catch (error) {
        console.warn(`星图跳过不可用的笔记：${record.fileName}`, error);
        return null;
      }
    }),
  );
}

function searchWorkspaces(): WorkspaceLocation[] {
  return [
    { kind: 'default' },
    ...workspaceDirectories.value.map((directory) => ({
      kind: 'custom' as const,
      dir: directory.dir,
    })),
  ];
}

function externalFilePaths(): string[] {
  return externalNotes.value.flatMap((record) => (record.path ? [record.path] : []));
}

async function loadStarMap(): Promise<void> {
  if (isLoading.value) return;
  isLoading.value = true;
  errorText.value = '';
  try {
    const { locations, workspaces, externalFiles } = await loadGraphLocations();
    await syncSearchIndex({ workspaces, externalFiles });
    graph.value = await fileOperations.getNoteGraph(locations);
    if (!graph.value.nodes.some((node) => node.id === selectedNodeId.value)) {
      selectedNodeId.value = graph.value.nodes[0]?.id ?? '';
    }
  } catch (error) {
    errorText.value = getErrorMessage(error);
  } finally {
    isLoading.value = false;
  }
}

function selectGraphItem(event: GraphEvent): void {
  if (event.dataType !== 'node' || !event.data || typeof event.data !== 'object') return;
  if (!('id' in event.data) || typeof event.data.id !== 'string') return;
  selectedNodeId.value = event.data.id;
}

async function openSelectedNote(): Promise<void> {
  if (!selectedNode.value) return;
  try {
    await openNote(selectedNode.value.location);
  } catch (error) {
    showSnackbar(`打开笔记失败：${getErrorMessage(error)}`, { color: 'error', timeout: 4000 });
  }
}

function formatGraphTooltip(event: GraphEvent): string {
  if (!event.data || typeof event.data !== 'object') return '';
  const data = event.data as Record<string, unknown>;
  if (event.dataType === 'edge') {
    const source = noteById.value.get(String(data.source))?.title ?? '';
    const target = noteById.value.get(String(data.target))?.title ?? '';
    return `${escapeHtml(source)} → ${escapeHtml(target)}<br/>${Number(data.mentionCount) || 0} 个提及块`;
  }
  const title = typeof data.name === 'string' ? data.name : '';
  return `${escapeHtml(title)}<br/>${Number(data.value) || 0} 条关联`;
}

function escapeHtml(value: string): string {
  const entities: Record<string, string> = {
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;',
  };
  return value.replace(/[&<>"']/g, (character) => entities[character]);
}

onMounted(() => void loadStarMap());
</script>

<template>
  <v-sheet class="star-map-page" color="surface">
    <Teleport to="#toolbar-actions" defer>
      <div class="star-map-toolbar-actions">
        <v-text-field
          v-model="filterText"
          :prepend-inner-icon="mdiMagnify"
          aria-label="筛选笔记"
          placeholder="筛选笔记"
          density="compact"
          variant="outlined"
          color="white"
          base-color="white"
          hide-details
          clearable
          class="star-map-search"
        />
        <span v-if="graph" class="star-map-count text-caption text-white">
          {{ graph.nodes.length }} 篇 · {{ graph.edges.length }} 条关系
        </span>
        <v-btn
          :icon="mdiRefresh"
          :loading="isLoading"
          color="white"
          variant="text"
          aria-label="刷新星图"
          @click="loadStarMap"
        />
      </div>
    </Teleport>
    <v-container fluid class="star-map-container">
      <v-alert
        v-if="errorText"
        type="error"
        variant="tonal"
        :icon="mdiAlertCircleOutline"
        class="mb-4"
      >
        星图加载失败：{{ errorText }}
      </v-alert>
      <v-alert v-if="searchIndexState.isSyncing" type="info" variant="tonal" class="mb-4">
        正在同步笔记关系索引…
      </v-alert>
      <v-alert v-if="searchIndexState.failed.length" type="warning" variant="tonal" class="mb-4">
        {{ searchIndexState.failed.length }} 个笔记索引失败，星图可能不完整。
      </v-alert>

      <v-row>
        <v-col cols="12" :lg="selectedNode ? 9 : 12">
          <v-card class="star-map-chart-card" variant="flat" border rounded="lg">
            <div v-if="isLoading && !graph" class="star-map-placeholder">
              <v-progress-circular indeterminate color="primary" />
              <span>正在构建笔记星图…</span>
            </div>
            <v-empty-state
              v-else-if="!errorText && graph && !graph.nodes.length"
              :icon="mdiOrbit"
              title="还没有可展示的笔记"
              text="添加笔记后，星图会根据富文本中的便签提及生成节点。"
            />
            <v-empty-state
              v-else-if="!errorText && graph && !visibleNodes.length"
              :icon="mdiMagnify"
              title="没有匹配的笔记"
              text="试试其他标题关键词。"
            />
            <VChart
              v-else-if="graph"
              class="star-map-chart"
              :option="graphOption"
              autoresize
              @click="selectGraphItem"
            />
            <div v-else class="star-map-placeholder">
              <v-btn color="primary" @click="loadStarMap">重试</v-btn>
            </div>
          </v-card>
          <div
            v-if="graph && graph.nodes.length && !graph.edges.length"
            class="text-body-2 text-medium-emphasis mt-3"
          >
            暂无提及关系。编辑富文本并输入 @ 选择便签，即可在星图中连接笔记。
          </div>
        </v-col>
        <v-col v-if="selectedNode" cols="12" lg="3">
          <v-card variant="flat" border rounded="lg">
            <v-card-item>
              <v-card-title>{{ selectedNode.title }}</v-card-title>
              <v-card-subtitle>{{ selectedNode.fileName }}.skn</v-card-subtitle>
            </v-card-item>
            <v-card-actions>
              <v-btn color="primary" :prepend-icon="mdiOpenInNew" block @click="openSelectedNote">
                打开笔记
              </v-btn>
            </v-card-actions>
            <v-divider />
            <v-list density="compact" lines="two">
              <v-list-subheader>相关笔记</v-list-subheader>
              <v-list-item
                v-for="neighbor in selectedNeighbors"
                :key="`${neighbor.direction}:${neighbor.node.id}`"
                :title="neighbor.node.title"
                :subtitle="`${neighbor.direction} · ${neighbor.mentionCount} 个提及块`"
                @click="selectedNodeId = neighbor.node.id"
              />
              <v-list-item
                v-if="!selectedNeighbors.length"
                title="暂无直接关联"
                subtitle="被其他笔记提及时会显示在这里"
              />
            </v-list>
          </v-card>
        </v-col>
      </v-row>
    </v-container>
  </v-sheet>
</template>

<style scoped>
.star-map-page {
  height: auto !important;
  min-height: 100%;
}

.star-map-container {
  max-width: 1600px;
  margin: 0 auto;
}

.star-map-toolbar-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.star-map-search {
  width: clamp(128px, 22vw, 240px);
}

.star-map-search :deep(.v-field__input),
.star-map-search :deep(.v-icon) {
  color: white;
}

.star-map-search :deep(.v-field__outline) {
  color: rgba(255, 255, 255, 0.72);
}

.star-map-count {
  white-space: nowrap;
}

.star-map-chart-card {
  min-height: 420px;
  overflow: hidden;
}

.star-map-chart {
  width: 100%;
  height: min(72vh, 760px);
  min-height: 420px;
}

.star-map-placeholder {
  display: flex;
  min-height: 420px;
  align-items: center;
  justify-content: center;
  gap: 12px;
}

@media (max-width: 600px) {
  .star-map-count {
    display: none;
  }
}
</style>
