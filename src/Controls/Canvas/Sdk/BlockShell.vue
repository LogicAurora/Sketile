<template>
  <!-- 根直接是块壳：几何、手柄、拖拽栏、设置菜单、虚拟化都由它接管 -->
  <SkCanvasComponentBase
    v-bind="shell.base"
    :icon="shell.icon"
    :title="shell.title"
    :natural-language-description="shell.naturalLanguageDescription"
    :width-changable="shell.widthChangable"
    :height-changable="shell.heightChangable"
    :settings-available="hasSettings"
    :settings-width="shell.settingsWidth"
    :virtualized="shell.virtualized"
    :snapshot="shell.snapshot"
  >
    <slot />
    <template v-if="hasSettings" #settings>
      <slot name="settings" />
    </template>
  </SkCanvasComponentBase>
</template>

<script setup lang="ts">
import { useSlots } from 'vue';

import SkCanvasComponentBase from '../Core/SkCanvasComponentBase.vue';

import { useBlockShell } from './blockContext.ts';

const shell = useBlockShell();
const slots = useSlots();
// 没有设置插槽时不该出现空按钮，同时告诉壳不要渲染设置入口
const hasSettings = !!slots.settings;
</script>
