<script setup lang="ts">
import { onScopeDispose, watch } from 'vue';
import { Tour } from '@vuetify/v0';
import type { TourKitReturn } from './useTourKit';
import TourKitCard from './TourKitCard.vue';

const props = defineProps<{
  tour: TourKitReturn;
  blocking?: boolean;
}>();

const tour = props.tour;
const state = props.tour.state;
const steps = props.tour._steps;

const CARD_MOVE_DURATION = 240;
const CARD_MOVE_EASING = 'cubic-bezier(0.2, 0, 0, 1)';

let activeCardEl: HTMLElement | null = null;
let pendingFromRect: DOMRect | null = null;
let moveAnimation: Animation | null = null;

// 必须赶在 leave 里旧目标 anchor-name 被摘掉前量位置；之后卡片会脱离锚点掉到兜底位置，再量就是错的
function onStepLeave() {
  moveAnimation?.cancel();
  moveAnimation = null;
  pendingFromRect = activeCardEl?.getBoundingClientRect() ?? null;
}

tour._tour.steps.on('leave', onStepLeave);

watch(state.isActive, (active) => {
  if (active) return;
  pendingFromRect = null;
  moveAnimation?.cancel();
  moveAnimation = null;
});

onScopeDispose(() => {
  tour._tour.steps.off('leave', onStepLeave);
  moveAnimation?.cancel();
  moveAnimation = null;
});

function onCardMount(el: HTMLElement) {
  activeCardEl = el;
  const fromRect = pendingFromRect;
  pendingFromRect = null;
  if (!fromRect || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;

  const toRect = el.getBoundingClientRect();
  const dx = fromRect.left - toRect.left;
  const dy = fromRect.top - toRect.top;
  if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;

  moveAnimation?.cancel();
  moveAnimation = el.animate(
    [{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'translate(0, 0)' }],
    { duration: CARD_MOVE_DURATION, easing: CARD_MOVE_EASING },
  );
}

function onCardUnmount(el: HTMLElement) {
  if (activeCardEl === el) {
    activeCardEl = null;
    moveAnimation?.cancel();
    moveAnimation = null;
  }
}
</script>

<template>
  <template v-if="state.isActive.value">
    <Tour.Highlight :blocking="blocking ?? false" :padding="8" />
    <Tour.Keyboard />

    <Tour.Root v-for="step in steps" :key="step.id" :step="step.id">
      <Tour.Content :placement="step.placement ?? 'bottom'">
        <TourKitCard :tour="tour" :step="step" @mount="onCardMount" @unmount="onCardUnmount" />
      </Tour.Content>
    </Tour.Root>
  </template>
</template>

<style>
.tour-kit-card {
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  border: 1px solid rgba(var(--v-border-color), 0.12);
  border-radius: 8px;
  padding: 16px;
  max-width: 320px;
  box-shadow: 0 2px 6px rgba(0, 0, 0, 0.12);
  pointer-events: auto;
}

.tour-kit-title {
  font-size: 15px;
  font-weight: 600;
  margin: 0 0 6px;
}

.tour-kit-content {
  font-size: 13px;
  line-height: 1.5;
  color: rgba(var(--v-theme-on-surface), 0.72);
  margin: 0 0 14px;
}

.tour-kit-waiting {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0 0 14px;
  padding: 8px 10px;
  border-radius: 6px;
  background: rgba(var(--v-theme-primary), 0.08);
  color: rgb(var(--v-theme-primary));
  font-size: 12px;
  line-height: 1.45;
}

.tour-kit-waiting-dot {
  flex-shrink: 0;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: currentColor;
  animation: tour-kit-pulse 1.2s ease-in-out infinite;
}

@keyframes tour-kit-pulse {
  0%,
  100% {
    opacity: 1;
    transform: scale(1);
  }
  50% {
    opacity: 0.4;
    transform: scale(0.7);
  }
}

.tour-target-blocked,
.tour-target-blocked * {
  cursor: not-allowed !important;
}

.tour-kit-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.tour-kit-btn {
  border: none;
  border-radius: 6px;
  padding: 6px 14px;
  font-size: 13px;
  cursor: pointer;
}

.tour-kit-btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.tour-kit-btn-primary {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.tour-kit-btn-secondary {
  background: transparent;
  color: rgb(var(--v-theme-on-surface));
  border: 1px solid rgba(var(--v-border-color), 0.24);
}

.tour-kit-skip {
  margin-top: 10px;
  background: none;
  border: none;
  font-size: 12px;
  color: rgba(var(--v-theme-on-surface), 0.5);
  cursor: pointer;
  padding: 0;
}

@media (prefers-reduced-motion: reduce) {
  .tour-kit-waiting-dot {
    animation: none;
  }
}
</style>
