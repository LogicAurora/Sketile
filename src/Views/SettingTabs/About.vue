<script setup lang="ts">
import { isTauri } from '@tauri-apps/api/core';
import {
  mdiAlertCircleOutline,
  mdiCheck,
  mdiClockOutline,
  mdiClose,
  mdiContentCopy,
  mdiCpu64Bit,
  mdiDownload,
  mdiGithub,
  mdiInformationOutline,
  mdiLaptop,
  mdiMonitor,
  mdiMonitorScreenshot,
  mdiPalette,
  mdiSourceCommit,
  mdiTagOutline,
  mdiTranslate,
  mdiWeb,
  mdiWindowMaximize,
} from '@mdi/js';
import { computed, ref } from 'vue';
import { useTheme } from 'vuetify';

import packageInfo from '../../../package.json';
import appIconUrl from '../../../src-tauri/icons/source/app-icon.svg';
import AboutUpdatePanel from './AboutUpdatePanel.vue';
import SkSettingsPageBase from './SkSettingsPageBase.vue';
import { useSecretKnock } from '../../utils/easterEggs';
import { saveDeveloperMode } from '../../utils/developerMode';
import { pendingSettingsTab } from '../../utils/settingsTabIntent';
import { BRAND_CHINESE_TAGLINE, BRAND_ENGLISH_TAGLINE } from '../../utils/brandCopy';

const COPYRIGHT_YEAR = 2026;
const COPY_FEEDBACK_DURATION = 2_000;
const SNACKBAR_DURATION = 3_000;

const gitCommit = import.meta.env.VITE_GIT_HASH || '未知';
const isCopyComplete = ref(false);
const copyError = ref('');
const appVersion = packageInfo.version;
const theme = useTheme();
const isSystemInfoOpen = ref(false);
const snackbar = ref(false);

const environment = computed(() => (isTauri() ? 'Tauri 桌面应用' : '浏览器预览'));
const systemPlatform = navigator.platform || '未知';
const browserInfo = navigator.userAgent;
const screenSize = `${window.screen.width} × ${window.screen.height}`;

interface SystemInfoRow {
  label: string;
  value: string;
  icon: string;
  isMono?: boolean;
}

interface SystemInfoGroup {
  title: string;
  items: SystemInfoRow[];
}

function collectVersionInfo(): SystemInfoGroup {
  return {
    title: '版本与构建',
    items: [
      { label: '应用版本', value: `v${appVersion}`, icon: mdiTagOutline },
      { label: 'Git 提交', value: gitCommit, icon: mdiSourceCommit },
      { label: '运行环境', value: environment.value, icon: mdiMonitor },
    ],
  };
}

function collectRuntimeInfo(): SystemInfoGroup {
  const scheme = window.matchMedia('(prefers-color-scheme: dark)').matches ? '深色' : '浅色';
  return {
    title: '运行环境',
    items: [
      { label: '系统平台', value: systemPlatform, icon: mdiLaptop },
      { label: '语言', value: navigator.language, icon: mdiTranslate },
      {
        label: '时区',
        value: Intl.DateTimeFormat().resolvedOptions().timeZone,
        icon: mdiClockOutline,
      },
      { label: '界面主题', value: theme.name.value, icon: mdiPalette },
      { label: '色彩偏好', value: scheme, icon: mdiPalette },
    ],
  };
}

function collectDeviceInfo(): SystemInfoGroup {
  const nav = navigator as Navigator & { deviceMemory?: number };
  return {
    title: '显示与设备',
    items: [
      { label: '屏幕尺寸', value: screenSize, icon: mdiMonitorScreenshot },
      {
        label: '窗口尺寸',
        value: `${window.innerWidth} × ${window.innerHeight}`,
        icon: mdiWindowMaximize,
      },
      { label: '设备像素比', value: String(window.devicePixelRatio), icon: mdiMonitorScreenshot },
      {
        label: 'CPU 核心数',
        value: String(navigator.hardwareConcurrency || '未知'),
        icon: mdiCpu64Bit,
      },
      {
        label: '设备内存',
        value: nav.deviceMemory ? `${nav.deviceMemory} GB` : '不可用',
        icon: mdiCpu64Bit,
      },
    ],
  };
}

function collectIdentifierInfo(): SystemInfoGroup {
  return {
    title: '依赖与标识',
    items: [
      { label: 'Tauri API', value: packageInfo.dependencies['@tauri-apps/api'], icon: mdiWeb },
      { label: '浏览器标识', value: browserInfo, icon: mdiWeb, isMono: true },
    ],
  };
}

const systemInfoGroups = computed<SystemInfoGroup[]>(() => [
  collectVersionInfo(),
  collectRuntimeInfo(),
  collectDeviceInfo(),
  collectIdentifierInfo(),
]);

const diagnosticText = computed(() =>
  systemInfoGroups.value
    .flatMap((group) => group.items)
    .map((item) => `${item.label}：${item.value}`)
    .join('\n'),
);

const quickLinks = [
  { name: '源代码', url: 'https://github.com/LogicAurora/Sketile', icon: mdiGithub },
  {
    name: '问题反馈',
    url: 'https://github.com/LogicAurora/Sketile/issues',
    icon: mdiAlertCircleOutline,
  },
  {
    name: '版本发布',
    url: 'https://github.com/LogicAurora/Sketile/releases',
    icon: mdiDownload,
  },
];

const openSourceProjects = [
  { name: 'Vue', url: 'https://github.com/vuejs/core' },
  { name: 'Vuetify', url: 'https://github.com/vuetifyjs/vuetify' },
  { name: 'Tauri', url: 'https://github.com/tauri-apps/tauri' },
  { name: 'ProseKit', url: 'https://github.com/ocavue/prosekit' },
  { name: 'ProseMirror', url: 'https://github.com/ProseMirror/prosemirror' },
  { name: 'KaTeX', url: 'https://github.com/KaTeX/KaTeX' },
  { name: 'highlight.js', url: 'https://github.com/highlightjs/highlight.js' },
  { name: 'Excalifont', url: 'https://github.com/excalidraw/excalidraw' },
  { name: '小赖字体', url: 'https://github.com/lxgw/kose-font' },
];

async function copyDiagnostics() {
  try {
    await navigator.clipboard.writeText(diagnosticText.value);
    isCopyComplete.value = true;
    copyError.value = '';
    window.setTimeout(() => {
      isCopyComplete.value = false;
    }, COPY_FEEDBACK_DURATION);
  } catch {
    copyError.value = '无法访问剪贴板，请检查系统权限。';
  }
}

function openDeveloperTab() {
  snackbar.value = true;
  void saveDeveloperMode(true).catch(() => undefined);
  pendingSettingsTab.value = 'developer';
}

const knockVersion = useSecretKnock(openDeveloperTab);
</script>

<template>
  <SkSettingsPageBase>
    <template #header>
      <section class="about-hero">
        <div class="about-hero-main">
          <v-img class="about-hero-mark" :src="appIconUrl" alt="Sketile 应用图标" />
          <div class="about-hero-copy">
            <p class="about-hero-eyebrow">{{ BRAND_ENGLISH_TAGLINE }}</p>
            <h1 class="about-hero-title">Sketile</h1>
            <p class="about-hero-tagline">{{ BRAND_CHINESE_TAGLINE }}</p>
          </div>
        </div>

        <div class="about-hero-links">
          <v-btn
            v-for="link in quickLinks"
            :key="link.name"
            :href="link.url"
            target="_blank"
            rel="noopener noreferrer"
            :prepend-icon="link.icon"
            variant="tonal"
            size="small"
            rounded="pill"
          >
            {{ link.name }}
          </v-btn>
        </div>

        <div class="about-hero-meta">
          <v-chip
            class="about-hero-version"
            size="small"
            variant="flat"
            color="primary"
            :prepend-icon="mdiTagOutline"
            title="点击版本号"
            @click="knockVersion"
          >
            v{{ appVersion }}
          </v-chip>
          <span class="hero-meta-item">
            <v-icon :icon="mdiSourceCommit" size="14" />
            {{ gitCommit }}
          </span>
          <span class="hero-meta-item">
            <v-icon :icon="mdiMonitor" size="14" />
            {{ environment }}
          </span>
          <v-btn
            class="about-hero-info"
            :prepend-icon="mdiInformationOutline"
            variant="text"
            size="small"
            @click="isSystemInfoOpen = true"
          >
            系统信息
          </v-btn>
        </div>
      </section>
    </template>

    <AboutUpdatePanel />

    <v-divider class="my-6" />

    <section class="settings-section credits-section">
      <div class="settings-section-head">
        <div>
          <div class="settings-section-title">开源鸣谢</div>
          <div class="settings-section-caption">
            感谢以下项目与社区贡献者，让 Sketile 得以持续成长。
          </div>
        </div>
      </div>
      <v-infinite-carousel class="keyword-strip" gap="3rem" tabindex="-1" draggable mask>
        <template #separator>
          <span class="separator">//</span>
        </template>
        <a
          v-for="project in openSourceProjects"
          :key="project.name"
          :href="project.url"
          target="_blank"
          rel="noopener noreferrer"
          class="keyword"
        >
          <span>{{ project.name }}</span>
        </a>
      </v-infinite-carousel>
      <div class="font-credits">
        <p class="font-credits-title">画布、批注与富文本使用以下字体：</p>
        <p>
          <a
            href="https://github.com/excalidraw/excalidraw"
            target="_blank"
            rel="noopener noreferrer"
          >
            Excalifont
          </a>
          — Copyright © 2024 Excalidraw · SIL Open Font License 1.1 ·
          <a
            href="https://github.com/LogicAurora/Sketile/blob/main/licenses/Excalifont/OFL.txt"
            target="_blank"
            rel="noopener noreferrer"
          >
            许可证
          </a>
        </p>
        <p>
          <a href="https://github.com/lxgw/kose-font" target="_blank" rel="noopener noreferrer">
            小赖字体
          </a>
          — Copyright © 2020–2024 LXGW；Copyright © 2014 Nozomi Seto · SIL Open Font License 1.1 ·
          <a
            href="https://github.com/LogicAurora/Sketile/blob/main/licenses/%E5%B0%8F%E8%B5%96%E5%AD%97%E4%BD%93/OFL.txt"
            target="_blank"
            rel="noopener noreferrer"
          >
            许可证
          </a>
        </p>
      </div>
    </section>

    <footer class="about-footer">
      <div class="footer-links">
        <a
          href="https://github.com/LogicAurora/Sketile/graphs/contributors"
          target="_blank"
          rel="noopener noreferrer"
        >
          贡献者
        </a>
        <span class="footer-dot">·</span>
        <a
          href="https://github.com/LogicAurora/Sketile/blob/main/LICENSE"
          target="_blank"
          rel="noopener noreferrer"
        >
          GPL-3.0-only
        </a>
        <span class="footer-dot">·</span>
        <a
          href="https://github.com/LogicAurora/Sketile/releases"
          target="_blank"
          rel="noopener noreferrer"
        >
          发布记录
        </a>
      </div>
      <div class="footer-copy">
        Copyright © {{ COPYRIGHT_YEAR }} 胡刘嘉毅 and the LogicAurora Authors
      </div>
    </footer>

    <v-dialog v-model="isSystemInfoOpen" max-width="640">
      <v-card rounded="lg">
        <div class="sysinfo-head">
          <div>
            <div class="sysinfo-title">系统信息</div>
            <div class="sysinfo-caption">当前运行环境的详细参数</div>
          </div>
          <div class="sysinfo-actions">
            <v-btn
              :prepend-icon="isCopyComplete ? mdiCheck : mdiContentCopy"
              :color="isCopyComplete ? 'success' : 'primary'"
              variant="tonal"
              size="small"
              @click="copyDiagnostics"
            >
              {{ isCopyComplete ? '已复制' : '复制全部' }}
            </v-btn>
            <v-btn
              :icon="mdiClose"
              variant="text"
              size="small"
              aria-label="关闭"
              @click="isSystemInfoOpen = false"
            />
          </div>
        </div>
        <v-divider />
        <div class="sysinfo-list">
          <section v-for="group in systemInfoGroups" :key="group.title" class="sysinfo-group">
            <h2 class="sysinfo-group-title">{{ group.title }}</h2>
            <div v-for="item in group.items" :key="item.label" class="sysinfo-row">
              <v-icon :icon="item.icon" size="16" class="sysinfo-icon" />
              <span class="sysinfo-label">{{ item.label }}</span>
              <span class="sysinfo-value" :class="{ 'sysinfo-value--mono': item.isMono }">
                {{ item.value }}
              </span>
            </div>
          </section>
        </div>
        <v-alert
          v-if="copyError"
          class="ma-4 mt-0"
          density="compact"
          type="error"
          variant="tonal"
          :icon="mdiAlertCircleOutline"
        >
          {{ copyError }}
        </v-alert>
      </v-card>
    </v-dialog>

    <v-snackbar v-model="snackbar" :timeout="SNACKBAR_DURATION" location="bottom">
      已开启开发者模式
    </v-snackbar>
  </SkSettingsPageBase>
</template>

<style scoped>
/* ---------- Hero ---------- */
.about-hero {
  position: relative;
  isolation: isolate;
  overflow: hidden;
  padding: 24px;
  border: 1px solid rgba(var(--v-theme-primary), 0.16);
  border-radius: 24px;
  background:
    radial-gradient(520px 240px at 88% -20%, rgba(var(--v-theme-primary), 0.2), transparent 70%),
    linear-gradient(135deg, rgba(var(--v-theme-primary), 0.12), rgba(var(--v-theme-primary), 0.03));
  color: rgb(var(--v-theme-on-surface));
}

/* 点阵呼应画布，从右上向左下淡出 */
.about-hero::before {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  background-image: radial-gradient(rgba(var(--v-theme-primary), 0.28) 1.1px, transparent 1.1px);
  background-size: 18px 18px;
  mask-image: linear-gradient(120deg, transparent 42%, rgba(0, 0, 0, 0.85) 100%);
  pointer-events: none;
}

.about-hero-main {
  display: flex;
  align-items: center;
  gap: 20px;
}

.about-hero-mark {
  flex: 0 0 88px;
  width: 88px;
  height: 88px;
  filter: drop-shadow(0 10px 20px rgba(31, 22, 92, 0.22));
}

.about-hero-copy {
  min-width: 0;
  flex: 1;
}

.about-hero-eyebrow {
  margin: 0;
  color: rgb(var(--v-theme-primary));
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.09em;
  text-transform: uppercase;
}

.about-hero-title {
  margin: 6px 0 0;
  font-size: 2.3rem;
  font-weight: 650;
  line-height: 1.05;
  letter-spacing: -0.035em;
}

.about-hero-tagline {
  max-width: 520px;
  margin: 10px 0 0;
  font-size: 0.92rem;
  line-height: 1.6;
  color: rgba(var(--v-theme-on-surface), 0.72);
}

.about-hero-links {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 22px;
}

.about-hero-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.09);
}

.about-hero-version {
  cursor: pointer;
  font-variant-numeric: tabular-nums;
}

.hero-meta-item {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 0.75rem;
  color: rgba(var(--v-theme-on-surface), 0.62);
}

.about-hero-info {
  margin-left: auto;
}

/* ---------- 系统信息弹窗 ---------- */
.sysinfo-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 16px 20px 12px;
}

.sysinfo-title {
  font-size: 1rem;
  font-weight: 600;
  line-height: 1.4;
}

.sysinfo-caption {
  margin-top: 2px;
  font-size: 0.78rem;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.sysinfo-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.sysinfo-list {
  max-height: 62vh;
  overflow-y: auto;
  padding: 6px 20px 16px;
}

.sysinfo-group + .sysinfo-group {
  margin-top: 8px;
}

.sysinfo-group-title {
  margin: 14px 0 4px;
  color: rgb(var(--v-theme-primary));
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.sysinfo-row {
  display: grid;
  grid-template-columns: 16px 96px minmax(0, 1fr);
  align-items: start;
  gap: 8px;
  padding: 7px 0;
  border-bottom: 1px solid rgba(var(--v-theme-on-surface), 0.06);
  font-size: 0.82rem;
}

.sysinfo-group .sysinfo-row:last-child {
  border-bottom: none;
}

.sysinfo-icon {
  margin-top: 2px;
  color: rgb(var(--v-theme-primary));
}

.sysinfo-label {
  color: rgba(var(--v-theme-on-surface), 0.58);
}

.sysinfo-value {
  color: rgb(var(--v-theme-on-surface));
  font-weight: 500;
  overflow-wrap: anywhere;
}

.sysinfo-value--mono {
  font-family: 'SFMono-Regular', Consolas, 'Liberation Mono', Menlo, monospace;
  font-size: 0.72rem;
  font-weight: 400;
  line-height: 1.55;
  color: rgba(var(--v-theme-on-surface), 0.72);
}

/* ---------- 鸣谢 ---------- */
.keyword-strip {
  padding-block: 8px;
  font-size: 1.75rem;
  font-weight: 900;
  user-select: none;
  cursor: grab;
}

.credit-group-title {
  padding-top: 4px;
  font-size: 0.76rem;
  font-weight: 600;
  color: rgba(var(--v-theme-on-surface), 0.56);
}

.keyword {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  padding-block: 1rem;
  color: rgb(var(--v-theme-on-surface));
  font-style: italic;
  text-transform: uppercase;
  text-decoration: none;
  white-space: nowrap;
  opacity: 0.5;
  transition: opacity 0.3s;
}
.keyword:hover {
  opacity: 1;
}

.separator {
  display: block;
  margin-top: -4px;
  letter-spacing: 0.2em;
  opacity: 0.5;
}

.font-credits {
  margin-top: 16px;
  padding: 12px 16px;
  border-left: 2px solid rgba(var(--v-theme-primary), 0.4);
  border-radius: 0 8px 8px 0;
  background: rgba(var(--v-theme-primary), 0.04);
}

.font-credits-title {
  margin: 0 0 6px;
  font-size: 0.75rem;
  font-weight: 500;
  color: rgb(var(--v-theme-on-surface));
}

.font-credits p {
  margin: 0;
  font-size: 0.75rem;
  line-height: 1.6;
  color: rgba(var(--v-theme-on-surface), 0.65);
}

.font-credits p + p {
  margin-top: 4px;
}

.font-credits a {
  color: rgb(var(--v-theme-primary));
  text-decoration: none;
}

.font-credits a:hover {
  text-decoration: underline;
}

/* ---------- 页脚 ---------- */
.about-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 20px;
  margin-top: 28px;
  padding-top: 16px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.08);
  color: rgba(var(--v-theme-on-surface), 0.55);
  font-size: 0.75rem;
}

.footer-links {
  display: flex;
  align-items: center;
  gap: 6px;
}

.footer-links a {
  color: rgb(var(--v-theme-primary));
  text-decoration: none;
}

.footer-links a:hover {
  text-decoration: underline;
}

.footer-dot {
  opacity: 0.5;
}

/* ---------- 响应式 ---------- */
@media (max-width: 600px) {
  .about-hero {
    padding: 18px;
    border-radius: 20px;
  }

  .about-hero-main {
    align-items: flex-start;
    gap: 14px;
  }

  .about-hero-mark {
    flex-basis: 64px;
    width: 64px;
    height: 64px;
  }

  .about-hero-title {
    font-size: 1.75rem;
  }

  .about-hero-tagline {
    font-size: 0.86rem;
  }

  .about-hero-info {
    margin-left: 0;
  }

  .credit-group {
    grid-template-columns: 1fr;
    gap: 6px;
  }

  .sysinfo-row {
    grid-template-columns: 16px 1fr;
  }

  .sysinfo-value {
    grid-column: 1 / -1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .credit-pill {
    transition: none;
  }
}
</style>
