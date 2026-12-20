import { buildMdrf, parseMdrf } from '../../src-wasm/pkg/src_wasm.js';

export interface MdrfMeta {
  title: string;
  description: string;
  tag: string[];
}

export interface MdrfArchiveSource {
  meta: MdrfMeta;
  content: string;
  componentData: Record<string, Record<string, string>>;
}

export interface ParsedMdrfArchive extends MdrfArchiveSource {}

let ready: Promise<void> | null = null;

export async function buildMdrfBlob(source: MdrfArchiveSource): Promise<Blob> {
  const bytes = buildMdrf(
    JSON.stringify(source.meta),
    source.content,
    JSON.stringify(source.componentData),
  );
  // wasm-bindgen 返回的是 wasm 堆上 Uint8Array 的切片（ArrayBufferLike），
  // 复制到独立的 ArrayBuffer 后再交给 Blob，避免 SharedArrayBuffer 的类型不兼容
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return new Blob([copy.buffer]);
}

export async function parseMdrfArchive(buffer: ArrayBuffer): Promise<ParsedMdrfArchive> {
  const json = parseMdrf(new Uint8Array(buffer));
  return JSON.parse(json) as ParsedMdrfArchive;
}
