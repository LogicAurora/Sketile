<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import type { TourKitReturn, TourStep } from './useTourKit';

const props = defineProps<{
  tour: TourKitReturn;
  step: TourStep;
}>();

const emit = defineEmits<{
  mount: [el: HTMLElement];
  unmount: [el: HTMLElement];
}>();

const state = props.tour.state;
const tour = props.tour;
const cardEl = ref<HTMLElement | null>(null);

onMounted(() => {
  if (cardEl.value) emit('mount', cardEl.value);
});

onBeforeUnmount(() => {
  if (cardEl.value) emit('unmount', cardEl.value);
});
</script>

<template>
  <div ref="cardEl" class="tour-kit-card">
    <h3 v-if="step.title" class="tour-kit-title">{{ step.title }}</h3>
    <p v-if="step.content" class="tour-kit-content">{{ step.content }}</p>

    <div v-if="step.isReady && !state.isReady.value" class="tour-kit-waiting">
      <span class="tour-kit-waiting-dot" />
      <span>{{ step.waitingText ?? '请按提示完成页面上的操作，完成后会自动继续' }}</span>
    </div>

    <div class="tour-kit-actions">
      <button
        v-if="!state.isFirst.value"
        class="tour-kit-btn tour-kit-btn-secondary"
        @click="tour.prev()"
      >
        上一步
      </button>
      <button
        class="tour-kit-btn tour-kit-btn-primary"
        :disabled="!state.isReady.value"
        @click="state.isLast.value ? tour.complete() : tour.next()"
      >
        {{ state.isLast.value ? '完成' : '下一步' }}
      </button>
    </div>

    <button class="tour-kit-skip" @click="tour.stop()">跳过引导</button>
  </div>
</template>
