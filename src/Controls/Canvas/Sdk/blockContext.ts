import { inject, type InjectionKey } from 'vue';

import type { SkCanvasComponentShellProps } from '../Core/SkCanvasComponentBase.types.ts';
import type { BlockContext } from './block.types.ts';

export const BLOCK_CONTEXT_KEY: InjectionKey<BlockContext> = Symbol('sk:block-context');
export const BLOCK_SHELL_KEY: InjectionKey<BlockShellProvide> = Symbol('sk:block-shell');

export interface BlockShellProvide {
  readonly base: SkCanvasComponentShellProps;
  readonly icon: string;
  readonly title: string;
  readonly naturalLanguageDescription: string;
  readonly widthChangable: boolean;
  readonly heightChangable: boolean;
  readonly virtualized: boolean;
  readonly snapshot: string;
  readonly settingsWidth?: number;
}

export const useBlockContext = <
  TConfig extends Record<string, unknown> = Record<string, unknown>,
>(): BlockContext<TConfig> => {
  const ctx = inject(BLOCK_CONTEXT_KEY, null);
  if (!ctx) throw new Error('useBlockContext 只能在 defineBlock 的块组件内调用');
  return ctx as BlockContext<TConfig>;
};

export const useBlockShell = (): BlockShellProvide => {
  const shell = inject(BLOCK_SHELL_KEY, null);
  if (!shell) throw new Error('BlockShell 只能在 defineBlock 的块组件内使用');
  return shell;
};
