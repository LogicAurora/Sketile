import { ref } from 'vue';
import type { VSnackbarQueueProps } from 'vuetify/types';

type SnackbarMessage = NonNullable<VSnackbarQueueProps['modelValue']>[number];

const DEFAULT_SNACKBAR_TIMEOUT = 3_000;

type SnackbarItemOptions = Omit<
  Extract<SnackbarMessage, object>,
  'text' | 'collapsed' | 'promise' | 'success' | 'error' | 'onDismiss'
>;

export type SnackbarOptions = SnackbarItemOptions;

export const appSnackbarQueue = ref<SnackbarMessage[]>([]);

// 队列组件自行接管出队与超时，这里只负责把消息交给全局队列
export function showSnackbar(text: string, options: SnackbarOptions = {}): void {
  appSnackbarQueue.value.push({ text, timeout: DEFAULT_SNACKBAR_TIMEOUT, ...options });
}
