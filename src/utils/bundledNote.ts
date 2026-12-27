import {
  fileOperations,
  noteFileLocationOf,
  workspaceLocationOf,
  type NoteFileLocation,
} from '../fileOperations';
import { parseSknArchive } from '../fileOperations/sknArchive';
import { invalidateNoteSetEntries } from './noteSetStore';
import { loadTagLibrary } from './tagStore';

export interface BundledNoteResult {
  fileName: string;
  created: boolean;
  tags: string[];
}

const BUNDLED_NOTE_URL = `${import.meta.env.BASE_URL}demo/tauri-vuetify3-md3.skn`;
// 与归档内 meta.title 一致，核对存在性时免去每次启动都解包解析
const BUNDLED_NOTE_FILE_NAME = 'Tauri + Vuetify 3：重塑 MD3 桌面开发';

async function writeArchiveComponentData(
  location: NoteFileLocation,
  componentData: Record<string, Record<string, string>>,
): Promise<void> {
  for (const [uuid, files] of Object.entries(componentData)) {
    for (const [path, contentBase64] of Object.entries(files)) {
      await fileOperations.writeComponentDataFile({ location, uuid, path, contentBase64 });
    }
  }
}

// 示例笔记随应用分发，两端都从同一份归档导入，保证网页与桌面默认便签集一致
export async function ensureBundledNote(): Promise<BundledNoteResult> {
  const location = noteFileLocationOf({ fileName: BUNDLED_NOTE_FILE_NAME });
  const existingNames = await fileOperations.fetchFileNames(workspaceLocationOf());
  if (existingNames.includes(BUNDLED_NOTE_FILE_NAME)) {
    const meta = await fileOperations.getNoteMeta(location);
    return { fileName: BUNDLED_NOTE_FILE_NAME, created: false, tags: meta.tag ?? [] };
  }
  const response = await fetch(BUNDLED_NOTE_URL);
  if (!response.ok) throw new Error(`读取内置示例笔记失败：HTTP ${response.status}`);
  const archive = await parseSknArchive(await response.arrayBuffer());
  // 新建笔记会往标签库补标签，先载入现有库避免启动早期把设置里的旧库覆盖掉
  await loadTagLibrary();
  await fileOperations.createNote({
    fileName: BUNDLED_NOTE_FILE_NAME,
    workspace: workspaceLocationOf(),
    meta: archive.meta,
  });
  try {
    await fileOperations.setNoteBody(location, archive.content, { recordActivity: false });
    await writeArchiveComponentData(location, archive.componentData);
  } catch (error) {
    await fileOperations.deleteNote(location).catch(() => undefined);
    throw error;
  }
  invalidateNoteSetEntries();
  return { fileName: BUNDLED_NOTE_FILE_NAME, created: true, tags: archive.meta.tag };
}
