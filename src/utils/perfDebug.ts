import { ref } from 'vue';

import { getSetting, setSetting } from './settingsStore';

export const PERF_HUD_SETTING_KEY = 'perf-hud';
export const PERF_LONG_TASK_LOG_SETTING_KEY = 'perf-long-task-log';

// 性能调试项只影响观测，不改变业务行为；开发者模式关闭时面板不渲染
export const isPerfHudEnabled = ref(false);
export const isPerfLongTaskLogEnabled = ref(false);

const isBooleanValue = (value: unknown): value is boolean => typeof value === 'boolean';

export async function loadPerfDebugSettings(): Promise<void> {
  const [hudEnabled, longTaskLogEnabled] = await Promise.all([
    getSetting<unknown>(PERF_HUD_SETTING_KEY),
    getSetting<unknown>(PERF_LONG_TASK_LOG_SETTING_KEY),
  ]);
  if (isBooleanValue(hudEnabled)) isPerfHudEnabled.value = hudEnabled;
  if (isBooleanValue(longTaskLogEnabled)) isPerfLongTaskLogEnabled.value = longTaskLogEnabled;
}

export async function savePerfHudEnabled(enabled: boolean): Promise<void> {
  isPerfHudEnabled.value = enabled;
  await setSetting(PERF_HUD_SETTING_KEY, enabled);
}

export async function savePerfLongTaskLogEnabled(enabled: boolean): Promise<void> {
  isPerfLongTaskLogEnabled.value = enabled;
  await setSetting(PERF_LONG_TASK_LOG_SETTING_KEY, enabled);
}
