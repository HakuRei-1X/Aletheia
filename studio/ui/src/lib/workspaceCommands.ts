import type labels from './workspaceCommands.json';
import type { ExportJob, ExportOptions } from './api';

type JobAction = 'cancel' | 'remove' | 'retry' | 'reveal';
export type DeliverAction =
  | {kind: 'target'; value: ExportOptions['platform']}
  | {kind: 'quality'; value: ExportOptions['quality']}
  | {kind: 'bitrate'; value: number}
  | {kind: 'hardware'; value: boolean}
  | {kind: 'queue' | 'export'}
  | {kind: 'job'; value: JobAction};

type WorkspaceAction = DeliverAction | {
  kind: 'video' | 'rename' | 'autosaves' | 'recent' | 'report' | 'library' | 'srt' | 'quit' | 'openRecent' | 'restore';
};

// Rust accepts only direct user requests from the same manifest. A changed
// command key must have a typed handler here before the build can pass.
const actions: Record<keyof typeof labels, WorkspaceAction> = {
  'Open video': {kind:'video'},
  'Rename project': {kind:'rename'},
  'Autosaves': {kind:'autosaves'},
  'Recent projects': {kind:'recent'},
  'View import report': {kind:'report'},
  'Medal clips and bookmarks': {kind:'library'},
  'Save lyrics (.srt)': {kind:'srt'},
  'Quit': {kind:'quit'},
  'Open recent project #': {kind:'openRecent'},
  'Open autosave #': {kind:'restore'},
  'Deliver': {kind:'queue'},
  'Add to render queue': {kind:'export'},
  'Original export': {kind:'target',value:'custom'},
  '1080p 287 MB export': {kind:'target',value:'tiktok'},
  '1080p 1 GB export': {kind:'target',value:'reel'},
  '1080p 100 MB export': {kind:'target',value:'story'},
  'Phone export': {kind:'target',value:'android'},
  'Small file quality': {kind:'quality',value:'fast'},
  'High quality': {kind:'quality',value:'high'},
  'Best quality': {kind:'quality',value:'maximum'},
  'Auto bitrate': {kind:'bitrate',value:1},
  '1.5x bitrate': {kind:'bitrate',value:1.5},
  '2x bitrate': {kind:'bitrate',value:2},
  '3x bitrate': {kind:'bitrate',value:3},
  '4x bitrate': {kind:'bitrate',value:4},
  'Enable GPU encoding': {kind:'hardware',value:true},
  'Disable GPU encoding': {kind:'hardware',value:false},
  'Cancel export #': {kind:'job',value:'cancel'},
  'Remove export #': {kind:'job',value:'remove'},
  'Retry export #': {kind:'job',value:'retry'},
  'Show export in folder #': {kind:'job',value:'reveal'},
};

export function workspaceCommand(label: string) {
  const match = / #([1-9]\d*)$/.exec(label);
  const key = match ? label.slice(0, -match[1].length) : label;
  if (!Object.hasOwn(actions, key) || key.endsWith('#') !== !!match) return;
  const index = match ? Number(match[1]) - 1 : -1;
  if (!Number.isSafeInteger(index)) return;
  return {action: actions[key as keyof typeof actions], index};
}

const allowed: Record<ExportJob['status'], readonly JobAction[]> = {
  queued: ['remove'], running: ['cancel'], cancelling: [], done: ['reveal'],
  failed: ['retry','remove'], cancelled: ['retry','remove'],
};
export function permitsJobAction(job: ExportJob, action: JobAction) {
  return allowed[job.status].includes(action);
}

// Resolve against the visible row first. A refresh may reorder the list.
// Refuse a changed target instead of applying an action to the next row.
export async function confirmJob(
  visible: ExportJob[], index: number, action: JobAction,
  confirm: (text:string) => boolean, refresh: () => Promise<{jobs: ExportJob[]}>,
) {
  const job = visible[index];
  if (!job || !permitsJobAction(job, action)) throw Error('That action is unavailable for this queue entry.');
  const {id, path, status} = job;
  if (action !== 'reveal' && !confirm(`${action === 'retry' ? 'Retry and write to' : action === 'remove' ? 'Remove from queue' : 'Cancel export'} “${path}”?`)) return;
  const current = (await refresh()).jobs[index];
  if (!current || current.id !== id || current.path !== path || current.status !== status) {
    throw Error('The queue changed. Check the entry and ask again.');
  }
  return current;
}
