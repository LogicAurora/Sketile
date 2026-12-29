<script setup lang="ts">
import { isTauri } from '@tauri-apps/api/core';
import { onMounted, onUnmounted, ref } from 'vue';
import { useRouter } from 'vue-router';

import packageInfo from '../../package.json';
import { clearLocalNotes, clearTestNotes, createTestNotes } from '../fileOperations';
import { previewUpdate, resetUpdateState } from '../lib/updateStore';
import { readUpdateChannel, saveUpdateChannel, type UpdateChannel } from '../lib/updater';
import { clearClipboardEntries } from '../utils/blockClipboard';
import { formatBytes } from '../utils/formatBytes';
import { getErrorMessage } from '../utils/getErrorMessage';
import { showSnackbar } from '../utils/appSnackbar';
import { openFirstRunSetup, resetFirstRunSetup } from '../utils/firstRunSetup';
import { clearHomeRecords } from '../utils/homeActivity';
import {
  invalidateNoteSetEntries,
  lastNoteSetLoad,
  loadNoteSetEntries,
} from '../utils/noteSetStore';
import { isDebugLoadingEnabled } from '../utils/routeTransition';
import {
  isPerfHudEnabled,
  isPerfLongTaskLogEnabled,
  savePerfHudEnabled,
  savePerfLongTaskLogEnabled,
} from '../utils/perfDebug';
import { removeSetting } from '../utils/settingsStore';
import { activateDemoMode, deactivateDemoMode, readDemoModeState } from '../utils/demoMode';
import {
  mdiCrop,
  mdiCameraOutline,
  mdiPlayCircleOutline,
  mdiStopCircleOutline,
  mdiChartTimelineVariant,
  mdiFormatListBulleted,
} from '@mdi/js';

const MAX_TEST_NOTE_COUNT = 500;
const DEFAULT_TEST_NOTE_COUNT = 200;
const UPDATE_MANIFEST_ROOT = 'https://raw.githubusercontent.com/LogicAurora/Sketile/main/channel';
const CHANNEL_OPTIONS: UpdateChannel[] = ['stable', 'beta', 'alpha'];
const TOUR_SETTING_KEYS = ['tour-home-done', 'tour-notesets-done'];

const SAMPLE_NOTES = `### ✨ 新功能

- 调试页可预览更新弹窗，浏览器里也能调样式
- 支持 **粗体**、\`行内代码\` 与 [链接](https://github.com/LogicAurora/Sketile)

### 🐛 问题修复

- 长清单滚动与字号表现

## 🙏 贡献者

- Sketile`;

const router = useRouter();
const path = ref('');
const isCapturePreviewOpen = ref(false);
const isFloatPreviewOpen = ref(false);
const isFloatMenuPreviewOpen = ref(false);
const capturePreviewFrame = ref<HTMLIFrameElement>();
const floatPreviewFrame = ref<HTMLIFrameElement>();
const floatMenuPreviewFrame = ref<HTMLIFrameElement>();

const isWebEnv = !isTauri();
const appVersion = packageInfo.version;
const gitCommit = import.meta.env.VITE_GIT_HASH || '未知';
const environment = isWebEnv ? '浏览器预览' : 'Tauri 桌面应用';
const storageUsage = ref('');

const testNoteCount = ref<string | number>(DEFAULT_TEST_NOTE_COUNT);
const isPerfBusy = ref(false);
const noteHint = ref('');
const perfHint = ref('');
const storeHint = ref('');

const updateChannel = ref(readUpdateChannel());
const isManifestBusy = ref(false);
const updateHint = ref('');
const isWipeDialogOpen = ref(false);
const isDemoBusy = ref(false);
const demoHint = ref('');
const demoState = ref(readDemoModeState());

onMounted(() => {
  void measureStorage();
  window.addEventListener('message', handlePreviewMessage);
});

onUnmounted(() => window.removeEventListener('message', handlePreviewMessage));

function handlePreviewMessage(event: MessageEvent<unknown>) {
  if (
    event.origin !== window.location.origin ||
    typeof event.data !== 'object' ||
    event.data === null ||
    !('type' in event.data)
  )
    return;
  if (
    event.source === capturePreviewFrame.value?.contentWindow &&
    event.data.type === 'capture-preview-close'
  )
    isCapturePreviewOpen.value = false;
  if (
    event.source === floatPreviewFrame.value?.contentWindow &&
    event.data.type === 'float-preview-menu'
  )
    isFloatMenuPreviewOpen.value = true;
  if (
    event.source === floatMenuPreviewFrame.value?.contentWindow &&
    event.data.type === 'float-menu-preview-capture'
  ) {
    isFloatMenuPreviewOpen.value = false;
    isCapturePreviewOpen.value = true;
  }
}

async function measureStorage() {
  if (!navigator.storage?.estimate) return;
  try {
    const { usage = 0, quota = 0 } = await navigator.storage.estimate();
    storageUsage.value = `${formatBytes(usage)} / ${formatBytes(quota)}`;
  } catch (error) {
    storageUsage.value = `读取失败：${getErrorMessage(error)}`;
  }
}

function selectChannel(value: unknown) {
  const matched = CHANNEL_OPTIONS.find((channel) => channel === value);
  if (!matched) return;
  updateChannel.value = matched;
  saveUpdateChannel(matched);
}

async function previewManifestUpdate() {
  isManifestBusy.value = true;
  try {
    const manifest = await fetchManifest(updateChannel.value);
    previewUpdate({
      version: manifest.version,
      currentVersion: `${appVersion}（${environment}）`,
      notes: manifest.notes,
    });
    updateHint.value = `已载入 ${updateChannel.value} 通道 ${manifest.version}`;
  } catch (error) {
    updateHint.value = `读取通道清单失败：${getErrorMessage(error)}`;
  } finally {
    isManifestBusy.value = false;
  }
}

async function fetchManifest(channel: UpdateChannel) {
  const response = await fetch(`${UPDATE_MANIFEST_ROOT}/${channel}-latest.json`, {
    cache: 'no-store',
  });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const manifest = (await response.json()) as { version?: unknown; notes?: unknown };
  if (typeof manifest.version !== 'string') throw new Error('清单缺少 version 字段');
  return {
    version: manifest.version,
    notes: typeof manifest.notes === 'string' ? manifest.notes : null,
  };
}

function previewSampleUpdate() {
  previewUpdate({
    version: '9.9.9-preview.1',
    currentVersion: `${appVersion}（调试）`,
    notes: SAMPLE_NOTES,
  });
  updateHint.value = '已载入示例日志';
}

function resetUpdatePreview() {
  resetUpdateState();
  updateHint.value = '';
}

const clearWebNotes = async () => {
  await clearLocalNotes();
  invalidateNoteSetEntries();
  showSnackbar('已清除网页端笔记存档', { timeout: 1500 });
};

// 笔记存档在 IndexedDB、设置与记录在 localStorage，两边都要清，清完刷新避免旧内存状态残留
async function wipeWebData() {
  localStorage.clear();
  await clearLocalNotes();
  invalidateNoteSetEntries();
  window.location.reload();
}

async function resetTours() {
  await Promise.all(TOUR_SETTING_KEYS.map((key) => removeSetting(key)));
  await resetFirstRunSetup();
  storeHint.value = '已重置新手引导';
}

function previewFirstRunSetup() {
  openFirstRunSetup();
}

function clearClipboard() {
  clearClipboardEntries();
  storeHint.value = '已清空画布剪贴板';
}

function clearHomeData() {
  clearHomeRecords();
  storeHint.value = '已清空首页活动与最近打开';
}

const SNACKBAR_BURST_COUNT = 5;

function previewSnackbar(kind: 'plain' | 'success' | 'error') {
  if (kind === 'success') {
    showSnackbar('操作成功', { color: 'success', timeout: 1500 });
    return;
  }
  if (kind === 'error') {
    showSnackbar('操作失败：这是一条错误提示', { color: 'error', timeout: 4000 });
    return;
  }
  showSnackbar('这是一条普通提示');
}

function previewSnackbarBurst() {
  for (let index = 1; index <= SNACKBAR_BURST_COUNT; index += 1) {
    showSnackbar(`队列消息 ${index}`, {
      color: index % 2 === 0 ? 'success' : 'error',
      timeout: 3000,
    });
  }
}

// 批量造样本只为压列表渲染与逐条取元信息的开销，只允许在浏览器端跑
async function generateTestNotes() {
  const count = Math.min(
    Math.max(Math.floor(Number(testNoteCount.value)) || 1, 1),
    MAX_TEST_NOTE_COUNT,
  );
  await createTestNotes(count);
  invalidateNoteSetEntries();
  noteHint.value = `已生成 ${count} 个测试便签`;
}

async function removeTestNotes() {
  const removed = await clearTestNotes();
  invalidateNoteSetEntries();
  noteHint.value = `已清除 ${removed} 个测试便签`;
}

async function measureNoteSetLoad(force: boolean) {
  isPerfBusy.value = true;
  try {
    await loadNoteSetEntries(undefined, force);
    perfHint.value = '';
  } catch (error) {
    perfHint.value = `测量失败：${getErrorMessage(error)}`;
  } finally {
    isPerfBusy.value = false;
  }
}

function updatePerfHud(value: unknown) {
  void savePerfHudEnabled(value === true).catch((error) => {
    perfHint.value = `保存性能面板设置失败：${getErrorMessage(error)}`;
  });
}

function updatePerfLongTaskLog(value: unknown) {
  void savePerfLongTaskLogEnabled(value === true).catch((error) => {
    perfHint.value = `保存长任务日志设置失败：${getErrorMessage(error)}`;
  });
}

async function enterDemoMode() {
  isDemoBusy.value = true;
  demoHint.value = '';
  try {
    const { fileName, createdNote, eventCount } = await activateDemoMode();
    demoHint.value = `已开启演示模式：${createdNote ? '导入' : '复用'}《${fileName}》，生成 ${eventCount} 条活动记录`;
  } catch (error) {
    demoHint.value = `开启演示模式失败：${getErrorMessage(error)}`;
  } finally {
    isDemoBusy.value = false;
    demoState.value = readDemoModeState();
  }
}

async function exitDemoMode() {
  isDemoBusy.value = true;
  demoHint.value = '';
  try {
    await deactivateDemoMode();
    demoHint.value = '已退出演示模式，原有记录已恢复';
  } catch (error) {
    demoHint.value = `退出演示模式失败：${getErrorMessage(error)}`;
  } finally {
    isDemoBusy.value = false;
    demoState.value = readDemoModeState();
  }
}
</script>
<template>
  <v-container>
    <v-expansion-panels>
      <v-expansion-panel>
        <v-expansion-panel-title>演示模式</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row class="align-center">
            <v-col cols="12" class="text-body-2">
              载入内置示例笔记《Tauri + Vuetify 3：重塑 MD3 桌面开发》，并生成近 180
              天的重度使用活动统计；便签集只使用这一篇示例，方便演示便签集与回顾统计页。
            </v-col>
          </v-row>
          <v-row class="align-center">
            <v-col cols="auto">
              <v-btn
                :loading="isDemoBusy"
                :disabled="!!demoState"
                :prepend-icon="mdiPlayCircleOutline"
                @click="enterDemoMode"
                >开启演示模式</v-btn
              >
            </v-col>
            <v-col cols="auto">
              <v-btn
                variant="tonal"
                :loading="isDemoBusy"
                :disabled="!demoState"
                :prepend-icon="mdiStopCircleOutline"
                @click="exitDemoMode"
                >退出演示模式</v-btn
              >
            </v-col>
            <v-col v-if="demoState" cols="12" sm="auto" class="text-caption text-medium-emphasis">
              当前示例：{{ demoState.fileName }}
            </v-col>
          </v-row>
          <v-row v-if="demoState" class="align-center">
            <v-col cols="auto">
              <v-btn
                variant="text"
                :prepend-icon="mdiChartTimelineVariant"
                @click="router.push('/stats')"
                >查看回顾与统计</v-btn
              >
            </v-col>
            <v-col cols="auto">
              <v-btn
                variant="text"
                :prepend-icon="mdiFormatListBulleted"
                @click="router.push('/set')"
                >查看便签集</v-btn
              >
            </v-col>
          </v-row>
          <v-row>
            <v-col cols="12" class="text-caption text-medium-emphasis">
              网页版与桌面版都内置同一份示例归档；开启会暂存当前活动、最近打开与标签库，退出时原样恢复。
            </v-col>
          </v-row>
          <v-row v-if="demoHint">
            <v-col class="text-body-2">{{ demoHint }}</v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>路由</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row>
            <v-col>
              <v-text-field v-model="path" label="路由" />
            </v-col>
            <v-col cols="auto">
              <v-btn @click="router.push(path)">跳转</v-btn>
            </v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>环境与存储</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row>
            <v-col cols="12" sm="6">版本 {{ appVersion }}</v-col>
            <v-col cols="12" sm="6">提交 {{ gitCommit }}</v-col>
            <v-col cols="12" sm="6">环境 {{ environment }}</v-col>
            <v-col cols="12" sm="6">存储占用 {{ storageUsage || '读取中…' }}</v-col>
          </v-row>
          <v-row>
            <v-col cols="auto">
              <v-btn variant="tonal" @click="measureStorage">刷新存储占用</v-btn>
            </v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel v-if="isWebEnv">
        <v-expansion-panel-title>截图与悬浮窗预览</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row class="align-center">
            <v-col cols="12" sm="6">
              <v-btn block :prepend-icon="mdiCrop" @click="isCapturePreviewOpen = true">
                预览截图界面
              </v-btn>
            </v-col>
            <v-col cols="12" sm="6">
              <v-btn
                block
                variant="tonal"
                :prepend-icon="mdiCameraOutline"
                @click="isFloatPreviewOpen = true"
              >
                预览悬浮球与菜单
              </v-btn>
            </v-col>
            <v-col cols="12" class="text-caption text-medium-emphasis">
              直接加载 capture.html、float.html 与
              float-menu.html；截图画面使用合成帧，不会访问桌面或写入笔记。
            </v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>更新</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row class="align-center">
            <v-col cols="12" sm="4">
              <v-select
                :model-value="updateChannel"
                :items="CHANNEL_OPTIONS"
                label="通道"
                hide-details
                @update:model-value="selectChannel"
              />
            </v-col>
            <v-col cols="auto">
              <v-btn :loading="isManifestBusy" @click="previewManifestUpdate"
                >读取通道清单并预览</v-btn
              >
            </v-col>
            <v-col cols="auto">
              <v-btn variant="tonal" @click="previewSampleUpdate">用示例日志预览</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn variant="text" @click="resetUpdatePreview">重置更新状态</v-btn>
            </v-col>
          </v-row>
          <v-row v-if="updateHint">
            <v-col class="text-body-2">{{ updateHint }}</v-col>
          </v-row>
          <v-row>
            <v-col class="text-caption text-medium-emphasis">
              网页端没有 updater 后端，这里只验证清单解析与弹窗渲染，不会真正下载安装。
            </v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>消息提示</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row class="align-center">
            <v-col cols="auto">
              <v-btn @click="previewSnackbar('plain')">普通提示</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn color="success" variant="tonal" @click="previewSnackbar('success')"
                >成功提示</v-btn
              >
            </v-col>
            <v-col cols="auto">
              <v-btn color="error" variant="tonal" @click="previewSnackbar('error')"
                >错误提示</v-btn
              >
            </v-col>
            <v-col cols="auto">
              <v-btn variant="tonal" @click="previewSnackbarBurst">连续发送 5 条</v-btn>
            </v-col>
          </v-row>
          <v-row>
            <v-col class="text-caption text-medium-emphasis">
              验证全局 snackbar 队列：多条消息会折叠堆叠，悬停可展开。
            </v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>储存与重置</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row class="align-center">
            <v-col cols="auto">
              <v-btn @click="clearWebNotes">清除网页端笔记存档</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn
                color="error"
                variant="tonal"
                :disabled="!isWebEnv"
                @click="isWipeDialogOpen = true"
                >清除全部网页数据</v-btn
              >
            </v-col>
          </v-row>
          <v-row class="align-center">
            <v-col cols="auto">
              <v-btn variant="text" @click="resetTours">重置新手引导</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn variant="text" @click="previewFirstRunSetup">预览初始设置弹窗</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn variant="text" @click="clearClipboard">清空画布剪贴板</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn variant="text" @click="clearHomeData">清空首页记录</v-btn>
            </v-col>
          </v-row>
          <v-row v-if="!isWebEnv">
            <v-col class="text-caption">桌面端笔记在本地目录，整库清除只对浏览器预览开放</v-col>
          </v-row>
          <v-row v-if="storeHint">
            <v-col class="text-body-2">{{ storeHint }}</v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>便签集渲染性能测试</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row class="align-center">
            <v-col cols="6">
              <v-text-field
                v-model.number="testNoteCount"
                type="number"
                :max="MAX_TEST_NOTE_COUNT"
                label="测试便签数量"
                hide-details
              />
            </v-col>
            <v-col cols="auto">
              <v-btn :disabled="!isWebEnv" @click="generateTestNotes">生成测试便签</v-btn>
            </v-col>
            <v-col cols="auto">
              <v-btn :disabled="!isWebEnv" @click="removeTestNotes">清除测试便签</v-btn>
            </v-col>
            <v-col v-if="!isWebEnv" cols="auto" class="text-caption"
              >桌面端禁用以免污染真实笔记目录</v-col
            >
          </v-row>
          <v-row v-if="noteHint">
            <v-col class="text-body-2">{{ noteHint }}</v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>便签集列表拉取性能测试</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row>
            <v-col cols="auto">
              <v-btn :disabled="isPerfBusy" @click="measureNoteSetLoad(false)"
                >测量列表加载（走缓存）</v-btn
              >
            </v-col>
            <v-col cols="auto">
              <v-btn :disabled="isPerfBusy" @click="measureNoteSetLoad(true)"
                >测量列表加载（强制重取）</v-btn
              >
            </v-col>
          </v-row>
          <v-row v-if="lastNoteSetLoad">
            <v-col class="text-body-2">
              最近一次：{{ lastNoteSetLoad.fromCache ? '缓存命中' : '重新拉取' }}，
              {{ lastNoteSetLoad.entryCount }} 条，{{ lastNoteSetLoad.durationMs.toFixed(1) }}
              ms
            </v-col>
          </v-row>
          <v-row v-if="perfHint">
            <v-col class="text-body-2">{{ perfHint }}</v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>性能调试</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row>
            <v-col cols="12">
              <v-switch
                :model-value="isPerfHudEnabled"
                color="primary"
                label="显示性能面板（FPS / 长任务 / DOM 统计）"
                hide-details
                @update:model-value="updatePerfHud"
              />
            </v-col>
            <v-col cols="12">
              <v-switch
                :model-value="isPerfLongTaskLogEnabled"
                color="primary"
                label="在控制台记录长任务（>50ms）"
                hide-details
                @update:model-value="updatePerfLongTaskLog"
              />
            </v-col>
          </v-row>
          <v-row v-if="perfHint">
            <v-col class="text-body-2">{{ perfHint }}</v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
      <v-expansion-panel>
        <v-expansion-panel-title>编辑笔记过渡动画测试</v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-row>
            <v-col>
              <v-switch v-model="isDebugLoadingEnabled" label="模拟后端慢速加载进度" hide-details />
            </v-col>
          </v-row>
        </v-expansion-panel-text>
      </v-expansion-panel>
    </v-expansion-panels>
    <v-dialog v-model="isCapturePreviewOpen" fullscreen :scrim="false">
      <v-card class="debug-preview-frame" color="surface" rounded="0">
        <iframe
          v-if="isCapturePreviewOpen"
          ref="capturePreviewFrame"
          class="debug-preview-frame__capture"
          src="/capture.html?preview=1"
          title="截图窗口预览"
        />
      </v-card>
    </v-dialog>
    <v-dialog v-model="isFloatPreviewOpen" max-width="480">
      <v-card>
        <v-card-title>悬浮球与菜单预览</v-card-title>
        <v-card-text class="debug-float-frame-wrap">
          <iframe
            v-if="isFloatPreviewOpen"
            ref="floatPreviewFrame"
            class="debug-preview-frame__float"
            src="/float.html?preview=1"
            title="悬浮球窗口预览"
          />
        </v-card-text>
        <v-card-actions>
          <v-spacer />
          <v-btn variant="text" @click="isFloatPreviewOpen = false">关闭</v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>
    <v-dialog v-model="isFloatMenuPreviewOpen" max-width="280">
      <v-card class="debug-menu-preview" color="surface" rounded="sm">
        <iframe
          v-if="isFloatMenuPreviewOpen"
          ref="floatMenuPreviewFrame"
          class="debug-menu-preview__frame"
          src="/float-menu.html?preview=1"
          title="屏幕中央的悬浮菜单预览"
        />
      </v-card>
    </v-dialog>
    <v-dialog v-model="isWipeDialogOpen" max-width="420">
      <v-card>
        <v-card-title>清除全部网页数据？</v-card-title>
        <v-card-text>
          会删除浏览器里的所有笔记存档、设置、引导标记与剪贴板记录，随后刷新页面。
        </v-card-text>
        <v-card-actions>
          <v-spacer />
          <v-btn variant="text" @click="isWipeDialogOpen = false">取消</v-btn>
          <v-btn color="error" @click="wipeWebData">确认清除</v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>
  </v-container>
</template>

<style scoped>
.debug-preview-frame {
  width: 100%;
  height: 100%;
  overflow: hidden;
}

.debug-preview-frame__capture {
  display: block;
  width: 100%;
  height: 100%;
  border: 0;
}

.debug-float-frame-wrap {
  display: flex;
  justify-content: center;
  padding: 0 16px 16px;
}

.debug-preview-frame__float {
  display: block;
  width: 304px;
  height: 360px;
  border: 0;
  background: transparent;
}

.debug-menu-preview {
  overflow: hidden;
}

.debug-menu-preview__frame {
  display: block;
  width: 280px;
  height: 320px;
  border: 0;
  background: transparent;
}
</style>
