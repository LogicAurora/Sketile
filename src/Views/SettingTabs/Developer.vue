<script setup lang="ts">
import { mdiBug, mdiTelescope } from '@mdi/js';
import { ref } from 'vue';
import { useRouter } from 'vue-router';

import SkSettingsPageBase from './SkSettingsPageBase.vue';
import { isDeveloperMode, saveDeveloperMode } from '../../utils/developerMode';
import {
  isPerfHudEnabled,
  isPerfLongTaskLogEnabled,
  savePerfHudEnabled,
  savePerfLongTaskLogEnabled,
} from '../../utils/perfDebug';

const router = useRouter();
const settingsError = ref('');

function reportSettingsError(error: unknown) {
  settingsError.value = error instanceof Error ? error.message : String(error);
}

function updateDeveloperMode(value: unknown) {
  void saveDeveloperMode(value === true).catch(reportSettingsError);
}

function updatePerfHud(value: unknown) {
  void savePerfHudEnabled(value === true).catch(reportSettingsError);
}

function updatePerfLongTaskLog(value: unknown) {
  void savePerfLongTaskLogEnabled(value === true).catch(reportSettingsError);
}

function openDebugPage() {
  void router.push('/debug');
}
</script>

<template>
  <SkSettingsPageBase title="开发者" subtitle="调试入口与测试块。" :icon="mdiBug">
    <section class="settings-section">
      <div class="settings-section-head">
        <div>
          <div class="settings-section-title">开发者模式</div>
          <div class="settings-section-caption">
            开启后将显示调试入口，允许访问调试页与测试块。请谨慎使用。
          </div>
        </div>
      </div>
      <v-switch
        :model-value="isDeveloperMode"
        color="primary"
        label="启用开发者工具"
        hide-details
        @update:model-value="updateDeveloperMode"
      />
      <div v-if="settingsError" class="text-error text-caption mt-2">
        {{ settingsError }}
      </div>
    </section>

    <section class="settings-section">
      <div class="settings-section-head">
        <div>
          <div class="settings-section-title">快捷入口</div>
          <div class="settings-section-caption">调试页提供对于性能与功能的快捷测试选项。</div>
        </div>
      </div>
      <div class="developer-actions">
        <v-btn :prepend-icon="mdiTelescope" variant="tonal" @click="openDebugPage"
          >打开调试页面</v-btn
        >
      </div>
    </section>

    <section class="settings-section">
      <div class="settings-section-head">
        <div>
          <div class="settings-section-title">性能调试</div>
          <div class="settings-section-caption">
            面板每秒采样一次，仅在开发者模式开启时显示；长任务日志输出到控制台。
          </div>
        </div>
      </div>
      <v-switch
        :model-value="isPerfHudEnabled"
        color="primary"
        label="显示性能面板（FPS / 长任务 / DOM 统计）"
        hide-details
        @update:model-value="updatePerfHud"
      />
      <v-switch
        :model-value="isPerfLongTaskLogEnabled"
        color="primary"
        label="在控制台记录长任务（>50ms）"
        hide-details
        @update:model-value="updatePerfLongTaskLog"
      />
    </section>
  </SkSettingsPageBase>
</template>

<style scoped>
.developer-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
}
</style>
