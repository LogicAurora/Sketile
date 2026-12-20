import { buildSkn, parseSkn } from '../../src-wasm/pkg/src_wasm.js';

export interface SknMeta {
  title: string;
  description: string;
  tag: string[];
}

export interface SknArchiveSource {
  meta: SknMeta;
  content: string;
  componentData: Record<string, Record<string, string>>;
}

export interface ParsedSknArchive extends SknArchiveSource {}

export async function buildSknBlob(source: SknArchiveSource): Promise<Blob> {
  const bytes = buildSkn(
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

export async function parseSknArchive(buffer: ArrayBuffer): Promise<ParsedSknArchive> {
  const json = parseSkn(new Uint8Array(buffer));
  return JSON.parse(json) as ParsedSknArchive;
}
