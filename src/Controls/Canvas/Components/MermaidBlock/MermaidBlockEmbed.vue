<template>
  <MermaidView
    :code="code"
    :read-only="readOnly === true"
    :show-title="false"
    @update:code="onCodeChange"
  />
</template>

<script setup lang="ts">
import { computed } from 'vue';

import MermaidView from './MermaidView.vue';

const props = defineProps<{
  code?: string;
  readOnly?: boolean;
  blockUuid?: string;
}>();

const emit = defineEmits<{
  (e: 'update-props', patch: Record<string, unknown>): void;
}>();

const code = computed(() => String(props.code ?? ''));

const onCodeChange = (value: string) => {
  emit('update-props', { code: value });
};
</script>
