<template>
  <div ref="rootRef" class="code-editor-container" @focusout="onFocusOut">
    <div v-if="showToolbar" class="toolbar" @mousedown.stop>
      <select
        class="language-select"
        :value="language"
        :disabled="readOnly"
        aria-label="语言"
        @change="onLanguageSelect"
      >
        <option v-for="option in languageOptions" :key="option.value" :value="option.value">
          {{ option.title }}
        </option>
      </select>
      <button type="button" class="copy-button" title="复制代码" @click="copyCode">复制</button>
    </div>

    <!-- 未聚焦只渲染静态高亮文本：避免每块常驻 CodeMirror 与整套 Vuetify 控件 -->
    <div
      v-if="!isEditing"
      class="code-static"
      :class="{
        'code-static--editable': !readOnly,
        'code-static--with-toolbar': showToolbar,
      }"
      @click="enterEdit"
    >
      <pre class="code-static-pre"><code
        class="code-static-code"
        :style="{ '--line-digits': lineDigitCount }"
      ><span
          v-for="(line, index) in highlightedLines"
          :key="index"
          class="code-static-line"
          v-html="line"
        /></code></pre>
    </div>
    <div
      v-else
      ref="editorHost"
      class="editor-host"
      :class="{ 'editor-host--with-toolbar': showToolbar }"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useTheme } from 'vuetify';
import { error as logError, warn } from '@tauri-apps/plugin-log';
import type { LanguageSupport } from '@codemirror/language';
import { classHighlighter, highlightTree } from '@lezer/highlight';

import { showSnackbar } from '../../../../utils/appSnackbar';

import { basicSetup } from 'codemirror';
import { Compartment, EditorState, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { oneDark } from '@codemirror/theme-one-dark';

import { javascript } from '@codemirror/lang-javascript';
import { python } from '@codemirror/lang-python';
import { html } from '@codemirror/lang-html';
import { css } from '@codemirror/lang-css';
import { json } from '@codemirror/lang-json';
import { cpp } from '@codemirror/lang-cpp';
import { java } from '@codemirror/lang-java';
import { go } from '@codemirror/lang-go';
import { rust } from '@codemirror/lang-rust';
import { php } from '@codemirror/lang-php';
import { sql } from '@codemirror/lang-sql';

interface CodeBlockEditorProps {
  code: string;
  language: string;
  readOnly?: boolean;
  showToolbar?: boolean;
}

interface CodeBlockEditorEmits {
  (e: 'update:code', value: string): void;
  (e: 'update:language', value: string): void;
  (e: 'update:focus'): void;
}

interface LanguageOption {
  title: string;
  value: string;
}

interface DocChange {
  from: number;
  to: number;
  insert: string;
}

const props = withDefaults(defineProps<CodeBlockEditorProps>(), {
  readOnly: false,
  showToolbar: true,
});

const emit = defineEmits<CodeBlockEditorEmits>();

const theme = useTheme();
const isDark = computed<boolean>(() => theme.global.name.value === 'dark');

const languageOptions: LanguageOption[] = [
  { title: '纯文本', value: 'plaintext' },
  { title: 'JavaScript', value: 'javascript' },
  { title: 'TypeScript', value: 'typescript' },
  { title: 'Python', value: 'python' },
  { title: 'HTML', value: 'html' },
  { title: 'CSS', value: 'css' },
  { title: 'JSON', value: 'json' },
  { title: 'SQL', value: 'sql' },
  { title: 'C++', value: 'cpp' },
  { title: 'Java', value: 'java' },
  { title: 'Go', value: 'go' },
  { title: 'Rust', value: 'rust' },
  { title: 'PHP', value: 'php' },
];

const rootRef = ref<HTMLElement | null>(null);
const editorHost = ref<HTMLElement | null>(null);
const isEditing = ref(false);

// 用 Compartment 让语言/主题/只读可以在同一个 EditorView 上动态切换
const languageCompartment: Compartment = new Compartment();
const themeCompartment: Compartment = new Compartment();
const readOnlyCompartment: Compartment = new Compartment();

let view: EditorView | null = null;

const languageSupportCache = new Map<string, LanguageSupport | null>();

const languageSupportOf = (lang: string): LanguageSupport | null => {
  if (languageSupportCache.has(lang)) return languageSupportCache.get(lang) ?? null;
  let support: LanguageSupport | null = null;
  switch (lang) {
    case 'javascript':
      support = javascript();
      break;
    case 'typescript':
      support = javascript({ typescript: true });
      break;
    case 'python':
      support = python();
      break;
    case 'html':
      support = html();
      break;
    case 'css':
      support = css();
      break;
    case 'json':
      support = json();
      break;
    case 'sql':
      support = sql();
      break;
    case 'cpp':
      support = cpp();
      break;
    case 'java':
      support = java();
      break;
    case 'go':
      support = go();
      break;
    case 'rust':
      support = rust();
      break;
    case 'php':
      support = php();
      break;
    default:
      support = null;
  }
  languageSupportCache.set(lang, support);
  return support;
};

const languageExtensionOf = (lang: string): Extension => languageSupportOf(lang) ?? [];

type HighlightParser = { parse(input: string): Parameters<typeof highlightTree>[0] };
const highlightParserCache = new Map<string, HighlightParser | null>();

const highlightParserOf = (lang: string): HighlightParser | null => {
  if (highlightParserCache.has(lang)) return highlightParserCache.get(lang) ?? null;
  const support = languageSupportOf(lang);
  const parser =
    (support?.language as unknown as { parser?: HighlightParser } | undefined)?.parser ?? null;
  highlightParserCache.set(lang, parser);
  return parser;
};

const HTML_ESCAPES: Record<string, string> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
};

const escapeHtml = (text: string): string => text.replace(/[&<>]/g, (char) => HTML_ESCAPES[char]);

interface HighlightRange {
  from: number;
  to: number;
  classes: string;
}

// 静态视图复用 CodeMirror 语言包的 Lezer 语法树做高亮，不创建 EditorView
const highlightToLines = (code: string, language: string): string[] => {
  const parser = highlightParserOf(language);
  const lines = code.split('\n');
  if (!parser) return lines.map(escapeHtml);

  const tree = parser.parse(code);
  const ranges: HighlightRange[] = [];
  highlightTree(tree, classHighlighter, (from, to, classes) => {
    ranges.push({ from, to, classes });
  });

  let lineStart = 0;
  return lines.map((line) => {
    const lineEnd = lineStart + line.length;
    const html = highlightLine(code, ranges, lineStart, lineEnd);
    lineStart = lineEnd + 1;
    return html;
  });
};

const highlightLine = (
  code: string,
  ranges: HighlightRange[],
  lineStart: number,
  lineEnd: number,
): string => {
  let html = '';
  let cursor = lineStart;
  for (const range of ranges) {
    if (range.to <= lineStart || range.from >= lineEnd) continue;
    const from = Math.max(range.from, lineStart);
    const to = Math.min(range.to, lineEnd);
    if (from > cursor) html += escapeHtml(code.slice(cursor, from));
    html += `<span class="${range.classes}">${escapeHtml(code.slice(from, to))}</span>`;
    cursor = to;
  }
  if (cursor < lineEnd) html += escapeHtml(code.slice(cursor, lineEnd));
  return html;
};

const highlightedLines = computed(() => highlightToLines(props.code, props.language));
const lineDigitCount = computed(() => {
  const lineCount = props.code.split('\n').length;
  return String(lineCount).length;
});

// 只读用 EditorState.readOnly 控制行为，EditorView.editable 控制能否获得焦点/弹出键盘
const readOnlyExtensionOf = (readOnly: boolean): Extension[] => [
  EditorState.readOnly.of(readOnly),
  EditorView.editable.of(!readOnly),
];

const themeExtensionOf = (dark: boolean): Extension => (dark ? oneDark : []);

const createEditor = (): void => {
  if (!editorHost.value || view) return;

  const state: EditorState = EditorState.create({
    doc: props.code,
    extensions: [
      basicSetup,
      languageCompartment.of(languageExtensionOf(props.language)),
      themeCompartment.of(themeExtensionOf(isDark.value)),
      readOnlyCompartment.of(readOnlyExtensionOf(props.readOnly)),
      EditorView.updateListener.of((update) => {
        if (!update.docChanged) return;
        emit('update:code', update.state.doc.toString());
      }),
    ],
  });

  view = new EditorView({
    state,
    parent: editorHost.value,
  });
  view.focus();
};

const destroyEditor = (): void => {
  view?.destroy();
  view = null;
};

// 点击静态视图才创建 EditorView，退出编辑就销毁，避免块数量叠加时每块常驻编辑器
const enterEdit = async (): Promise<void> => {
  if (props.readOnly || isEditing.value) return;
  isEditing.value = true;
  await nextTick();
  emit('update:focus');
  createEditor();
};

const exitEdit = (): void => {
  if (!isEditing.value) return;
  destroyEditor();
  isEditing.value = false;
};

const onFocusOut = (event: FocusEvent): void => {
  const root = rootRef.value;
  const next = event.relatedTarget;
  if (root && next instanceof Node && root.contains(next)) return;
  exitEdit();
};

// 画布空白 mousedown 会 preventDefault 阻止焦点转移，只靠 focusout 会留在编辑态；捕获阶段点击外部立即退出
const onGlobalPointerDown = (event: PointerEvent): void => {
  if (!isEditing.value) return;
  const root = rootRef.value;
  if (root && event.target instanceof Node && root.contains(event.target)) return;
  exitEdit();
};

const syncExternalCode = (): void => {
  if (!view) return;
  const current: string = view.state.doc.toString();
  if (current === props.code) return;
  // 外部内容变化时整体替换；只换 config 不会触发几何刷新，这里不需要保留光标
  const changes: DocChange = { from: 0, to: current.length, insert: props.code };
  view.dispatch({ changes });
};

watch(
  () => props.language,
  (lang: string): void => {
    view?.dispatch({
      effects: languageCompartment.reconfigure(languageExtensionOf(lang)),
    });
  },
);

watch(
  () => props.readOnly,
  (readOnly: boolean): void => {
    if (readOnly) exitEdit();
    view?.dispatch({
      effects: readOnlyCompartment.reconfigure(readOnlyExtensionOf(readOnly)),
    });
  },
);

watch(isDark, (dark: boolean): void => {
  view?.dispatch({
    effects: themeCompartment.reconfigure(themeExtensionOf(dark)),
  });
});

watch(
  () => props.code,
  (): void => syncExternalCode(),
);

const onLanguageSelect = (event: Event): void => {
  const select = event.target as HTMLSelectElement | null;
  emit('update:language', select?.value ?? 'plaintext');
};

const copyCode = async (): Promise<void> => {
  const text: string = props.code;
  if (!text) {
    warn('没有代码可复制');
    return;
  }
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
    } else {
      const fallback: HTMLTextAreaElement = document.createElement('textarea');
      fallback.value = text;
      fallback.style.position = 'fixed';
      fallback.style.opacity = '0';
      document.body.appendChild(fallback);
      fallback.select();
      document.execCommand('copy');
      document.body.removeChild(fallback);
    }
    showSnackbar('代码已复制到剪贴板');
  } catch (error) {
    const message: string = error instanceof Error ? error.message : String(error);
    logError('复制失败: ' + message);
    alert('复制失败，请手动复制代码。\n错误信息：' + message);
  }
};

onMounted(() => {
  window.addEventListener('pointerdown', onGlobalPointerDown, true);
});

onBeforeUnmount(() => {
  window.removeEventListener('pointerdown', onGlobalPointerDown, true);
  destroyEditor();
});
</script>

<style scoped>
.code-editor-container {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  min-width: 300px;
  min-height: 200px;
}

.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  box-sizing: border-box;
  flex: 0 0 40px;
  height: 40px;
  min-height: 40px;
  padding: 2px 6px;
  background-color: rgb(var(--v-theme-surface, 246, 248, 250));
  border: 1px solid var(--v-theme-border, #e1e4e8);
  border-bottom: none;
  border-radius: 6px 6px 0 0;
}

.code-static {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  border: 1px solid var(--v-theme-border, #e1e4e8);
  border-radius: 6px;
  background-color: rgb(var(--v-theme-surface, 246, 248, 250));
  color: rgb(var(--v-theme-on-surface, 0, 0, 0));
}

.code-static--editable {
  cursor: text;
}

.code-static--with-toolbar {
  border-top: none;
  border-radius: 0 0 6px 6px;
}

.code-static-pre {
  margin: 0;
  padding: 4px 0;
  height: 100%;
  box-sizing: border-box;
  overflow: auto;
  white-space: pre;
  font-family: 'JetBrains Mono', 'Fira Code', 'Cascadia Code', 'Consolas', 'Courier New', monospace;
  font-size: 14px;
  line-height: 1.5;
  tab-size: 2;
  --tok-comment: #8a8f98;
  --tok-keyword: #a626a4;
  --tok-atom: #0184bc;
  --tok-string: #50a14f;
  --tok-number: #986801;
  --tok-name: #383a42;
  --tok-property: #e45649;
  --tok-type: #c18401;
  --tok-function: #4078f2;
  --tok-operator: #0184bc;
  --tok-punctuation: #383a42;
}

.v-theme--dark .code-static-pre {
  --tok-comment: #7f848e;
  --tok-keyword: #c678dd;
  --tok-atom: #d19a66;
  --tok-string: #98c379;
  --tok-number: #d19a66;
  --tok-name: #e06c75;
  --tok-property: #e06c75;
  --tok-type: #e5c07b;
  --tok-function: #61afef;
  --tok-operator: #56b6c2;
  --tok-punctuation: #abb2bf;
}

.code-static-code {
  counter-reset: code-line;
}

.code-static-line {
  display: block;
  position: relative;
  min-height: 1.5em;
  padding: 0 4px 0 calc(var(--line-digits) * 1ch + 18px);
  counter-increment: code-line;
}

.code-static-line::before {
  content: counter(code-line);
  position: absolute;
  left: 0;
  width: calc(var(--line-digits) * 1ch + 12px);
  box-sizing: border-box;
  padding-right: 8px;
  color: #858899;
  text-align: right;
  user-select: none;
}

.code-static-pre :deep(.tok-comment) {
  color: var(--tok-comment);
  font-style: italic;
}

.code-static-pre :deep(.tok-keyword),
.code-static-pre :deep(.tok-macroName) {
  color: var(--tok-keyword);
}

.code-static-pre :deep(.tok-atom),
.code-static-pre :deep(.tok-bool) {
  color: var(--tok-atom);
}

.code-static-pre :deep(.tok-string),
.code-static-pre :deep(.tok-string2) {
  color: var(--tok-string);
}

.code-static-pre :deep(.tok-number),
.code-static-pre :deep(.tok-literal) {
  color: var(--tok-number);
}

.code-static-pre :deep(.tok-variableName) {
  color: var(--tok-name);
}

.code-static-pre :deep(.tok-variableName.tok-definition),
.code-static-pre :deep(.tok-variableName2) {
  color: var(--tok-function);
}

.code-static-pre :deep(.tok-propertyName) {
  color: var(--tok-property);
}

.code-static-pre :deep(.tok-typeName),
.code-static-pre :deep(.tok-className),
.code-static-pre :deep(.tok-namespace) {
  color: var(--tok-type);
}

.code-static-pre :deep(.tok-operator) {
  color: var(--tok-operator);
}

.code-static-pre :deep(.tok-punctuation) {
  color: var(--tok-punctuation);
}

.code-static-pre :deep(.tok-link),
.code-static-pre :deep(.tok-url),
.code-static-pre :deep(.tok-labelName),
.code-static-pre :deep(.tok-meta),
.code-static-pre :deep(.tok-heading) {
  color: var(--tok-function);
}

.code-static-pre :deep(.tok-inserted) {
  color: var(--tok-string);
}

.code-static-pre :deep(.tok-deleted),
.code-static-pre :deep(.tok-invalid) {
  color: var(--tok-property);
}

.code-static-pre :deep(.tok-strong) {
  font-weight: 700;
}

.code-static-pre :deep(.tok-emphasis) {
  font-style: italic;
}

.language-select {
  max-width: 160px;
  height: 32px;
  padding: 0 6px;
  font-size: 13px;
  color: inherit;
  border: 1px solid var(--v-theme-border, #e1e4e8);
  border-radius: 4px;
  background-color: rgb(var(--v-theme-surface, 246, 248, 250));
}

.copy-button {
  height: 32px;
  padding: 0 10px;
  font-size: 13px;
  color: inherit;
  border: 1px solid var(--v-theme-border, #e1e4e8);
  border-radius: 4px;
  background: transparent;
  cursor: pointer;
}

.editor-host {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  border: 1px solid var(--v-theme-border, #e1e4e8);
  border-radius: 6px;
  background-color: rgb(var(--v-theme-surface, 246, 248, 250));
}

.editor-host--with-toolbar {
  border-top: none;
  border-radius: 0 0 6px 6px;
}

.editor-host :deep(.cm-editor) {
  height: 100%;
  font-family: 'JetBrains Mono', 'Fira Code', 'Cascadia Code', 'Consolas', 'Courier New', monospace;
  font-size: 14px;
}

.editor-host :deep(.cm-scroller) {
  overflow: auto;
}

.editor-host :deep(.cm-editor.cm-focused) {
  outline: none;
}
</style>
