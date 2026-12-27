<script setup lang="ts">
import { computed, ref } from 'vue';
import { mdiChevronDown, mdiClose, mdiNoteTextOutline } from '@mdi/js';

import { Z_LAYER } from './Canvas/Core/zIndex';
import { activeTabKey, editorTabs, isEditorTabUnsaved, type EditorTab } from '../utils/editorTabs';

const emit = defineEmits<{
  select: [tab: EditorTab];
  close: [tab: EditorTab];
}>();

const isMenuOpen = ref(false);
const unsavedCount = computed(
  () => editorTabs.value.filter((tab) => isEditorTabUnsaved(tab.key)).length,
);
const hasUnsavedTabs = computed(() => unsavedCount.value > 0);

function selectTab(tab: EditorTab): void {
  isMenuOpen.value = false;
  if (tab.key === activeTabKey.value) return;
  emit('select', tab);
}

function closeTab(tab: EditorTab): void {
  emit('close', tab);
}
</script>

<template>
  <Teleport to=".canvas-container" defer>
    <Transition name="editor-tabs">
      <div
        v-if="editorTabs.length > 1"
        class="editor-tabs-anchor"
        :style="{ zIndex: Z_LAYER.editorTabs }"
        @click.stop
        @mousedown.stop
        @mouseup.stop
        @pointerdown.stop
        @pointerup.stop
      >
        <v-menu
          v-model="isMenuOpen"
          location="bottom end"
          transition="slide-y-transition"
          :close-on-content-click="false"
          offset="8"
        >
          <template #activator="{ props: activatorProps }">
            <v-badge
              :model-value="hasUnsavedTabs"
              :content="unsavedCount > 9 ? '9+' : unsavedCount"
              color="warning"
              location="top right"
            >
              <v-btn
                v-bind="activatorProps"
                v-tooltip:right="'切换标签'"
                :aria-expanded="isMenuOpen"
                :aria-label="`切换标签（共 ${editorTabs.length} 个）`"
                icon
                size="small"
                variant="tonal"
                class="editor-tabs-trigger"
              >
                <v-icon
                  :icon="mdiChevronDown"
                  size="20"
                  class="editor-tabs-trigger-icon"
                  :class="{ 'editor-tabs-trigger-icon--open': isMenuOpen }"
                />
              </v-btn>
            </v-badge>
          </template>

          <v-list density="compact" class="editor-tabs-menu">
            <v-list-item
              v-for="tab in editorTabs"
              :key="tab.key"
              :active="tab.key === activeTabKey"
              :prepend-icon="mdiNoteTextOutline"
              @click="selectTab(tab)"
            >
              <v-list-item-title class="text-body-2">{{ tab.title }}</v-list-item-title>
              <template #append>
                <v-chip
                  v-if="isEditorTabUnsaved(tab.key)"
                  size="x-small"
                  color="warning"
                  variant="tonal"
                  class="mr-1"
                  title="有未保存的修改"
                  aria-label="有未保存的修改"
                >
                  未保存
                </v-chip>
                <v-btn
                  :icon="mdiClose"
                  size="x-small"
                  variant="text"
                  aria-label="关闭标签"
                  @click.stop="closeTab(tab)"
                />
              </template>
            </v-list-item>
          </v-list>
        </v-menu>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.editor-tabs-anchor {
  position: absolute;
  top: 12px;
  left: 12px;
  pointer-events: auto;
}

.editor-tabs-menu {
  min-width: 240px;
  max-width: 320px;
}

.editor-tabs-trigger-icon {
  transition: transform 200ms cubic-bezier(0.4, 0, 0.2, 1);
}

.editor-tabs-trigger-icon--open {
  transform: rotate(180deg);
}

.editor-tabs-enter-active,
.editor-tabs-leave-active {
  transition:
    opacity 160ms ease,
    translate 160ms ease;
}

.editor-tabs-enter-from,
.editor-tabs-leave-to {
  opacity: 0;
  translate: 0 -8px;
}

@media (prefers-reduced-motion: reduce) {
  .editor-tabs-enter-active,
  .editor-tabs-leave-active {
    transition-duration: 1ms;
  }
}
</style>
