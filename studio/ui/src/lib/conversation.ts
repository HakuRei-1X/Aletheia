import type { CommandOptions } from './api';
import type { Lookup, Reference } from './references';
import { writable } from 'svelte/store';
import type { CelineAnswer, CelineDraft, CelineReviewTarget, CelineSpotlight, ItemId, Update } from './api';

export interface Message {
  id: number;
  from: 'you' | 'celine';
  text: string;
  drafts?: CelineDraft[];
  matches?: CelineAnswer['matches'];
  matchRevision?: number;
  kept?: number | null;
  error?: boolean;
  setup?: boolean;
  references?: Reference[];
  lookup?: boolean;
}

export interface ConversationState {
  sessionId: number | null;
  revision: number;
  messages: Message[];
  steps: string[];
  composer: string;
  previewing: number | null;
  undoable: number | null;
  turnId: number | null;
  thinking: boolean;
  busy: boolean;
  ready: boolean;
}

export type Intent =
  | { type: 'stop'; turnId: number }
  | { type: 'reference'; lookup: Lookup; clear: boolean }
  | { type: 'compose'; text: string }
  | { type: 'send'; text: string }
  | { type: 'preview'; id: number }
  | { type: 'keep'; id: number }
  | { type: 'undo'; id: number }
  | { type: 'jump'; message: number; index: number }
  | { type: 'review'; id: number; check: number };

export interface EditorActions {
  playhead: () => number;
  selected: () => ItemId | null;
  options?: () => CommandOptions;
  onkept: (update: Update) => void | Promise<void>;
  onundo: () => boolean | void | Promise<boolean | void>;
  onredo: () => void | Promise<unknown>;
  onaction: (name: string) => void | Promise<unknown>;
  onpreview: () => void | Promise<void>;
  onspotlight: (target: CelineSpotlight) => void | Promise<unknown>;
  onreviewtarget: (target: CelineReviewTarget) => void | Promise<unknown>;
}

type Stop = () => void;
export interface ChatTransport {
  listen: <T>(event: string, listener: (event: T) => void) => Promise<Stop>;
  emit: (event: string, payload: unknown) => Promise<void>;
}

export interface ChatBackend {
  lookup: (lookup: Lookup) => Promise<Reference[]>;
  ask: (request: string, history: string[], time: number, selected: ItemId | null, turnId: number, options?:CommandOptions) => Promise<CelineAnswer>;
  cancel: (turnId: number) => Promise<boolean>;
  preview: (id: number | null) => Promise<void>;
  keep: (id: number) => Promise<Update>;
  step: (listener: (text: string, turnId: number) => void) => Stop;
  say: (listener: (text: string) => void) => Stop;
  setupPrefix: string;
}

const HELLO = 'celine-chat-hello';
const STATE = 'celine-chat-state';
const INTENT = 'celine-chat-intent';

type Client = { client: string };
type Command = Client & { sequence: number; sessionId: number | null; intent: Intent };
type Snapshot = Client & { sequence: number; serial: number; state: ConversationState };

const initialState = (): ConversationState => ({
  sessionId: null, revision: 0, messages: [], steps: [], composer: '',
  previewing: null, undoable: null, turnId: null, thinking: false, busy: false, ready: false,
});

// Only Rust knows which sections a proposal needs. Keep the controls until
// the bounded backend queue evicts the ID. Timeline review targets, however,
// are only valid on the revision they were checked against.
function retainDrafts(messages: Message[], newest: number) {
  return messages.map(message => message.kept === undefined && message.drafts?.some(d => newest - d.id >= 16)
    ? { ...message, drafts: message.drafts.filter(d => newest - d.id < 16) }
    : message);
}

export function createEditorConversation(transport: ChatTransport, backend: ChatBackend) {
  let state = initialState();
  const store = writable(state);
  let editor: EditorActions | null = null;
  let mirror: Client & { sequence: number } | null = null;
  let serial = 0;
  let nextMessage = 0;
  let nextTurn = Date.now();
  let job: { stopped: boolean; sessionId: number | null; type: Intent['type'] } | null = null;

  function publish() {
    if (mirror) void transport.emit(STATE, { ...mirror, serial, state } satisfies Snapshot).catch(() => {});
  }

  function update(patch: Partial<ConversationState>) {
    state = { ...state, ...patch };
    serial++;
    store.set(state);
    publish();
  }

  function append(message: Omit<Message, 'id'>) {
    update({ messages: [...state.messages, { ...message, id: ++nextMessage }] });
  }

  function report(error: unknown) {
    const text = String(error);
    const setup = text.startsWith(backend.setupPrefix);
    append({ from: 'celine', text: setup ? text.slice(backend.setupPrefix.length) : text, error: true, setup });
  }

  function setProject(sessionId: number | null, revision: number) {
    if (state.sessionId !== sessionId) {
      update({ ...initialState(), sessionId, revision, busy: job !== null, ready: state.ready });
    } else if (revision > state.revision) {
      update({ revision, previewing: null, undoable: null, messages: state.messages.map(message => message.kept === undefined && message.drafts
        ? { ...message, drafts: message.drafts.map(d => ({ ...d, review: undefined })) } : message) });
    }
  }

  function draftMessage(id: number, kept: boolean) {
    return state.messages.find((message) =>
      (kept ? message.kept === id : message.kept === undefined) && message.drafts?.some((draft) => draft.id === id));
  }

  async function dispatch(intent: Intent) {
    if (intent.type === 'compose') {
      if (intent.text !== state.composer) update({ composer: intent.text });
      return;
    }
    if (intent.type === 'stop') {
      const running = job;
      if (!running || running.stopped || running.type !== 'send' || state.turnId !== intent.turnId) return;
      running.stopped = true;
      update({ turnId: null, steps: ['Stopping…'] });
      // A click can arrive before the asynchronous command registers in Rust.
      try {
        while (job === running && !await backend.cancel(intent.turnId)) {
          await new Promise(resolve => setTimeout(resolve, 40));
        }
      } catch (error) {
        if (job === running && state.sessionId === running.sessionId) report(error);
      }
      return;
    }
    const actions = editor;
    if (!actions || job) return;
    if (intent.type === 'jump') {
      const message = state.messages.find(m => m.id === intent.message);
      const match = message?.matches?.[intent.index];
      if (!match || message?.matchRevision !== state.revision || state.previewing !== null) return;
      const sessionId = state.sessionId;
      try { await actions.onreviewtarget({ kind: 'time', time: match.start }); }
      catch (error) { if (state.sessionId === sessionId) report(error); }
      return;
    }
    if (intent.type === 'review') {
      const message = draftMessage(intent.id, false) ?? (state.undoable === intent.id && draftMessage(intent.id, true));
      const check = message && message.drafts?.find((draft) => draft.id === intent.id)?.review?.[intent.check];
      if (check && check.target) {
        const sessionId = state.sessionId;
        const revision = state.revision;
        try {
          let target = check.target;
          if (message.kept === undefined && target.kind !== 'control') {
            if (state.previewing !== intent.id) {
              await backend.preview(intent.id);
              if (sessionId !== state.sessionId || revision !== state.revision) return;
              update({ previewing: intent.id });
              await actions.onpreview();
            }
            if (target.kind === 'item') target = { kind: 'time', time: target.time };
          }
          if (sessionId === state.sessionId && revision === state.revision) await actions.onreviewtarget(target);
        }
        catch (error) { if (sessionId === state.sessionId) report(error); }
      }
      return;
    }
    const active = { stopped: false, sessionId: state.sessionId, type: intent.type };
    const isCurrent = () => !active.stopped && active.sessionId === state.sessionId;
    let startingRevision = state.revision;
    const stillCurrent = () => isCurrent() && startingRevision === state.revision;

    if (intent.type === 'reference') {
      job = active;
      const { source, input } = intent.lookup;
      const provider = source === 'wiki' ? 'Wikipedia' : source === 'web' ? 'Brave Search' : 'Public page';
      update({ busy:true, thinking:true, steps:['Checking ' + provider], ...(intent.clear ? {composer:''} : {}) });
      append({ from:'you', text: provider + ' · ' + input, lookup:true });
      try {
        const references = await backend.lookup(intent.lookup);
        if (isCurrent()) append({ from:'celine', lookup:true, references,
          text: source === 'link' ? 'Page excerpt' : 'Sources from ' + provider });
      } catch (error) {
        if (isCurrent()) report(error);
      } finally {
        job = null;
        update({ busy:false, thinking:false, steps:[] });
      }
      return;
    }
    if (intent.type === 'send') {
      if (!intent.text.trim()) return;
    } else if (intent.type === 'undo') {
      if (state.undoable !== intent.id || !draftMessage(intent.id, true)) return;
    } else if (!draftMessage(intent.id, false)) {
      return;
    }

    job = active;
    update(intent.type === 'send' ? { busy: true, composer: '' } : { busy: true });
    try {
      switch (intent.type) {
        case 'send': {
          const request = intent.text.trim();
          const past = state.messages.filter((message) => !message.error && !message.lookup)
            .map((message) => `${message.from === 'you' ? 'You' : 'Envy'} · ${message.text}`);
          if (state.previewing !== null) {
            await backend.preview(null);
            if (!isCurrent()) return;
            await actions.onpreview();
            if (!isCurrent()) return;
          }
          const selection = actions.selected();
          startingRevision = state.revision;
          const turnId = ++nextTurn;
          update({
            steps: [], thinking: true, turnId, previewing: null,
            messages: [...state.messages, { from: 'you', text: request, id: ++nextMessage }],
          });
          const answer = await backend.ask(request, past, actions.playhead(), selection, turnId, actions.options?.());
          if (!isCurrent()) return;
          update({ turnId: null });
          const drafts = answer.drafts.length ? answer.drafts : undefined;
          if (drafts) update({ messages: retainDrafts(state.messages, Math.max(...drafts.map(d => d.id))) });
          append({
            from: 'celine',
            text: answer.reply || (drafts ? 'Here are some drafts.' : 'I can help with editing and tools in this app.'),
            matches: answer.matches, matchRevision: answer.matches ? startingRevision : undefined,
            drafts,
          });
          if (!stillCurrent()) break;
          if (answer.seek !== undefined && Number.isFinite(answer.seek)) {
            await actions.onreviewtarget({ kind: 'time', time: answer.seek });
          }
          else if (answer.spotlight) await actions.onspotlight(answer.spotlight);
          else if (answer.action === 'undo') await actions.onundo();
          else if (answer.action === 'redo') await actions.onredo();
          else if (answer.action) await actions.onaction(answer.action);
          break;
        }
        case 'preview': {
          const id = state.previewing === intent.id ? null : intent.id;
          await backend.preview(id);
          if (!stillCurrent()) return;
          update({ previewing: id });
          await actions.onpreview();
          break;
        }
        case 'keep': {
          const message = draftMessage(intent.id, false)!;
          const group = message.drafts?.find(d => d.id === intent.id)?.group;
          const kept = await backend.keep(intent.id);
          if (!isCurrent() || kept.session_id !== active.sessionId) return;
          const latest = kept.revision >= state.revision;
          if (latest) setProject(kept.session_id, kept.revision);
          update({
            previewing: null,
            undoable: latest ? intent.id : null,
            messages: state.messages.map((current) => {
              if (current.id === message.id) return { ...message, kept: intent.id };
              if (group !== undefined && current.drafts?.some(d => d.group === group)) return { ...current, kept: null };
              return current;
            }),
          });
          if (latest) await actions.onkept(kept);
          break;
        }
        case 'undo':
          if (await actions.onundo() && isCurrent()) {
            update({ undoable: null, messages: state.messages.map((message) =>
              message.kept === intent.id ? { ...message, kept: null } : message) });
            append({ from: 'celine', text: 'Undone. Your edit is back the way it was.' });
          }
          break;
      }
    } catch (error) {
      if (isCurrent()) report(error);
    } finally {
      job = null;
      if (active.stopped && active.sessionId === state.sessionId) {
        append({ from: 'celine', text: 'Stopped.' });
      }
      update({ busy: false, thinking: false, turnId: null, steps: [] });
    }
  }

  function connect(actions: EditorActions) {
    editor = actions;
    update({ ready: true });
    const step = backend.step((text, turnId) => {
      if (turnId !== state.turnId) return;
      if (job?.type === 'send' && !job.stopped && state.thinking && job.sessionId === state.sessionId) update({ steps: [...state.steps, text] });
    });
    const say = backend.say((text) => {
      if (job?.type === 'send' && !job.stopped && state.thinking && job.sessionId === state.sessionId) append({ from: 'celine', text });
    });
    const hello = transport.listen<Client>(HELLO, ({ client }) => {
      mirror = { client, sequence: 0 };
      publish();
    });
    const incoming = transport.listen<Command>(INTENT, (command) => {
      if (command.client !== mirror?.client || command.sequence <= mirror.sequence) return;
      mirror = { client: command.client, sequence: command.sequence };
      const before = serial;
      if (command.sessionId === state.sessionId) void dispatch(command.intent);
      if (serial === before) publish();
    });
    return () => {
      editor = null;
      mirror = null;
      step();
      say();
      void Promise.all([hello, incoming]).then((stops) => stops.forEach((stop) => stop())).catch(() => {});
    };
  }

  return { subscribe: store.subscribe, connect, dispatch, setProject };
}

export function createPoppedConversation(transport: ChatTransport, client: string) {
  let state = initialState();
  const store = writable(state);
  let serial = -1;
  let sequence = 0;
  let composer: { sequence: number; text: string } | null = null;
  let working: number | null = null;

  function connect() {
    let live = true;
    const incoming = transport.listen<Snapshot>(STATE, (snapshot) => {
      if (!live || snapshot.client !== client || snapshot.serial < serial) return;
      serial = snapshot.serial;
      const switched = snapshot.state.sessionId !== state.sessionId;
      if (switched || (composer && snapshot.sequence >= composer.sequence)) composer = null;
      if (switched || (working !== null && snapshot.sequence >= working)) working = null;
      state = {
        ...snapshot.state,
        composer: composer?.text ?? snapshot.state.composer,
        busy: working !== null || snapshot.state.busy,
      };
      store.set(state);
    });
    void incoming.then(() => { if (live) return transport.emit(HELLO, { client } satisfies Client); }).catch(() => {});
    return () => {
      live = false;
      void incoming.then((stop) => stop()).catch(() => {});
    };
  }

  function dispatch(intent: Intent) {
    if (!state.ready || (state.busy && intent.type !== 'compose' && intent.type !== 'stop')) return;
    const command = { client, sequence: ++sequence, sessionId: state.sessionId, intent };
    if (intent.type === 'compose') {
      composer = { sequence, text: intent.text };
      state = { ...state, composer: intent.text };
    } else {
      working = sequence;
      state = { ...state, busy: true };
    }
    store.set(state);
    void transport.emit(INTENT, command).catch(() => {
      if (working === command.sequence) {
        working = null;
        state = { ...state, busy: false };
        store.set(state);
      }
    });
  }

  return { subscribe: store.subscribe, connect, dispatch };
}

export type Conversation = Pick<ReturnType<typeof createEditorConversation>, 'subscribe'> & {
  dispatch: (intent: Intent) => void | Promise<void>;
};
