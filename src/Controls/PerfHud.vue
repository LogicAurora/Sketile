<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';

import { Z_LAYER } from './Canvas/Core/zIndex';
import { isDeveloperMode } from '../utils/developerMode';
import { isPerfHudEnabled, isPerfLongTaskLogEnabled } from '../utils/perfDebug';

const REFRESH_INTERVAL_MS = 1000;
const LONG_TASK_TYPE = 'longtask';
const BYTES_PER_MB = 1024 * 1024;

interface PerfSnapshot {
  fps: number;
  worstFrameMs: number;
  longTasks: number;
  nodes: number;
  blocks: number;
  heapMb: number | null;
}

const EMPTY_SNAPSHOT: PerfSnapshot = {
  fps: 0,
  worstFrameMs: 0,
  longTasks: 0,
  nodes: 0,
  blocks: 0,
  heapMb: null,
};

const snapshot = ref<PerfSnapshot>({ ...EMPTY_SNAPSHOT });
const isVisible = computed(() => isDeveloperMode.value && isPerfHudEnabled.value);
// 只开长任务日志时不显示面板，仍需观察器在后台工作
const isObserving = computed(
  () => isDeveloperMode.value && (isPerfHudEnabled.value || isPerfLongTaskLogEnabled.value),
);

let rafId = 0;
let observer: PerformanceObserver | null = null;
let windowStart = 0;
let lastFrame = 0;
let framesInWindow = 0;
let worstFrameMs = 0;
let longTasksInWindow = 0;

// Chromium 非标准字段，读取失败按不可用处理
const readHeapMb = (): number | null => {
  const memory = (performance as Performance & { memory?: { usedJSHeapSize?: number } }).memory;
  if (!memory?.usedJSHeapSize) return null;
  return memory.usedJSHeapSize / BYTES_PER_MB;
};

const takeSnapshot = (now: number) => {
  const elapsedMs = now - windowStart;
  snapshot.value = {
    fps: elapsedMs > 0 ? Math.round((framesInWindow * 1000) / elapsedMs) : 0,
    worstFrameMs,
    longTasks: longTasksInWindow,
    nodes: document.getElementsByTagName('*').length,
    blocks: document.querySelectorAll('.drag-wrapper').length,
    heapMb: readHeapMb(),
  };
  windowStart = now;
  framesInWindow = 0;
  worstFrameMs = 0;
  longTasksInWindow = 0;
};

const onFrame = (now: number) => {
  if (lastFrame) worstFrameMs = Math.max(worstFrameMs, now - lastFrame);
  lastFrame = now;
  framesInWindow += 1;
  if (now - windowStart >= REFRESH_INTERVAL_MS) takeSnapshot(now);
  rafId = requestAnimationFrame(onFrame);
};

const onLongTasks = (list: PerformanceObserverEntryList) => {
  for (const entry of list.getEntries()) {
    longTasksInWindow += 1;
    if (isPerfLongTaskLogEnabled.value) {
      console.warn(`[perf] 长任务 ${entry.duration.toFixed(1)}ms`, entry);
    }
  }
};

const isLongTaskSupported = () =>
  typeof PerformanceObserver !== 'undefined' &&
  PerformanceObserver.supportedEntryTypes?.includes(LONG_TASK_TYPE) === true;

const startFrameLoop = () => {
  snapshot.value = { ...EMPTY_SNAPSHOT };
  windowStart = performance.now();
  lastFrame = 0;
  framesInWindow = 0;
  worstFrameMs = 0;
  longTasksInWindow = 0;
  rafId = requestAnimationFrame(onFrame);
};

const stopFrameLoop = () => {
  if (rafId) cancelAnimationFrame(rafId);
  rafId = 0;
};

const startObserver = () => {
  if (observer || !isLongTaskSupported()) return;
  observer = new PerformanceObserver(onLongTasks);
  observer.observe({ type: LONG_TASK_TYPE, buffered: false });
};

const stopObserver = () => {
  observer?.disconnect();
  observer = null;
  longTasksInWindow = 0;
};

watch(isVisible, (visible) => (visible ? startFrameLoop() : stopFrameLoop()), { immediate: true });
watch(isObserving, (observing) => (observing ? startObserver() : stopObserver()), {
  immediate: true,
});
onUnmounted(() => {
  stopFrameLoop();
  stopObserver();
});
</script>

<template>
  <div v-if="isVisible" class="perf-hud" :style="{ zIndex: Z_LAYER.perfHud }">
    <div>FPS {{ snapshot.fps }} · 最长帧 {{ snapshot.worstFrameMs.toFixed(1) }}ms</div>
    <div>
      长任务 {{ snapshot.longTasks }} · 节点 {{ snapshot.nodes }} · 块 {{ snapshot.blocks }}
    </div>
    <div>JS 堆 {{ snapshot.heapMb === null ? '—' : `${snapshot.heapMb.toFixed(1)} MB` }}</div>
  </div>
</template>

<style scoped>
.perf-hud {
  position: fixed;
  top: 48px;
  right: 12px;
  padding: 6px 10px;
  border-radius: 6px;
  background: rgba(0, 0, 0, 0.72);
  color: #fff;
  font:
    12px/1.5 ui-monospace,
    monospace;
  pointer-events: none;
  user-select: none;
  white-space: nowrap;
}
</style>
