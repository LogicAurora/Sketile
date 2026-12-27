import { fileOperations, noteFileLocationOf, workspaceLocationOf } from '../fileOperations';
import { ensureBundledNote, type BundledNoteResult } from './bundledNote';
import { editorTabs, removeEditorTab } from './editorTabs';
import { buildDemoActivity } from './demoActivity';
import {
  loadFileActivity,
  loadRecentNotes,
  replaceFileActivity,
  replaceRecentNotes,
  type FileActivityEvent,
  type RecentNote,
} from './homeActivity';
import { invalidateNoteSetEntries } from './noteSetStore';
import { rememberTags, replaceTagLibrary, snapshotTagLibrary, type TagEntry } from './tagStore';

export interface DemoModeState {
  fileName: string;
  createdNote: boolean;
}

export interface DemoActivationResult extends DemoModeState {
  eventCount: number;
}

interface DemoBackup extends DemoModeState {
  activity: FileActivityEvent[];
  recentNotes: RecentNote[];
  tagLibrary: TagEntry[];
}

const DEMO_BACKUP_KEY = 'sketile:demo-mode-backup';

function readBackup(): DemoBackup | null {
  const stored = localStorage.getItem(DEMO_BACKUP_KEY);
  if (!stored) return null;
  try {
    const parsed = JSON.parse(stored) as Partial<DemoBackup>;
    if (typeof parsed.fileName !== 'string') return null;
    return {
      fileName: parsed.fileName,
      createdNote: parsed.createdNote === true,
      activity: Array.isArray(parsed.activity) ? parsed.activity : [],
      recentNotes: Array.isArray(parsed.recentNotes) ? parsed.recentNotes : [],
      tagLibrary: Array.isArray(parsed.tagLibrary) ? parsed.tagLibrary : [],
    };
  } catch (error) {
    console.error('读取演示模式备份失败', error);
    return null;
  }
}

async function restoreDemoBackup(backup: DemoBackup): Promise<void> {
  replaceFileActivity(backup.activity);
  replaceRecentNotes(backup.recentNotes);
  await replaceTagLibrary(backup.tagLibrary);
}

async function removeDemoNote(fileName: string): Promise<void> {
  for (const tab of editorTabs.value) {
    if (tab.draft || tab.filePath || tab.dir || tab.fileName !== fileName) continue;
    removeEditorTab(tab.key);
  }
  const fileNames = await fileOperations.fetchFileNames(workspaceLocationOf());
  if (!fileNames.includes(fileName)) return;
  await fileOperations.deleteNote(noteFileLocationOf({ fileName }));
}

export function readDemoModeState(): DemoModeState | null {
  const backup = readBackup();
  if (!backup) return null;
  return { fileName: backup.fileName, createdNote: backup.createdNote };
}

export async function activateDemoMode(): Promise<DemoActivationResult> {
  if (readBackup()) throw new Error('演示模式已经开启');
  const backup: DemoBackup = {
    fileName: '',
    createdNote: false,
    activity: loadFileActivity(),
    recentNotes: loadRecentNotes(),
    tagLibrary: await snapshotTagLibrary(),
  };
  let imported: BundledNoteResult | null = null;
  try {
    imported = await ensureBundledNote();
    const events = buildDemoActivity(new Date());
    replaceFileActivity(events);
    replaceRecentNotes([{ fileName: imported.fileName, openedAt: Date.now() }]);
    await rememberTags(imported.tags);
    const persisted: DemoBackup = {
      ...backup,
      fileName: imported.fileName,
      createdNote: imported.created,
    };
    localStorage.setItem(DEMO_BACKUP_KEY, JSON.stringify(persisted));
    invalidateNoteSetEntries();
    return {
      fileName: imported.fileName,
      createdNote: imported.created,
      eventCount: events.length,
    };
  } catch (error) {
    if (imported?.created) await removeDemoNote(imported.fileName).catch(() => undefined);
    await restoreDemoBackup(backup).catch(() => undefined);
    throw error;
  }
}

export async function deactivateDemoMode(): Promise<void> {
  const backup = readBackup();
  if (!backup) throw new Error('演示模式当前未开启');
  let removeError: unknown;
  if (backup.createdNote) {
    removeError = await removeDemoNote(backup.fileName).catch((error: unknown) => error);
  }
  await restoreDemoBackup(backup);
  localStorage.removeItem(DEMO_BACKUP_KEY);
  invalidateNoteSetEntries();
  if (removeError) throw removeError;
}
