<template>
  <BlockShell>
    <MermaidView :code="code" :read-only="ctx.readOnly" @update:code="onCodeChange" />
  </BlockShell>
</template>

<script setup lang="ts">
import { computed } from 'vue';

import type { MermaidBlockConfig } from '../Registry/canvasComponents.ts';
import BlockShell from '../Sdk/BlockShell.vue';
import { useBlockContext } from '../Sdk/blockContext.ts';
import MermaidView from './MermaidBlock/MermaidView.vue';

const ctx = useBlockContext<MermaidBlockConfig>();
const code = computed(() => String(ctx.config.code ?? ''));

const onCodeChange = (value: string) => {
  ctx.setConfig({ code: value });
};
</script>
