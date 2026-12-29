<script setup lang="ts">
import { computed } from 'vue';
import { appSnackbarQueue } from '../utils/appSnackbar';

const APP_SNACKBAR_MAX_VISIBLE = 3;

withDefaults(defineProps<{ location?: 'bottom' | 'left' }>(), { location: 'bottom' });

const queue = computed({
  get: () => appSnackbarQueue.value,
  set: (items) => {
    appSnackbarQueue.value = items;
  },
});
</script>

<template>
  <v-snackbar-queue
    v-model="queue"
    :collapsed="true"
    :location="location"
    :total-visible="APP_SNACKBAR_MAX_VISIBLE"
  />
</template>
