import { invoke } from '@tauri-apps/api/core';
import type { Reference } from './references';
import {
  askCeline, cancelCeline, emitAll, keepDraft, listenAll, onCelineSay, onCelineStep, previewDraft, SETUP,
} from './api';
import { createEditorConversation, createPoppedConversation } from './conversation';

const transport = { listen: listenAll, emit: emitAll };

export const editorConversation = createEditorConversation(transport, {
  lookup: ({ source, input }) => invoke<Reference[]>('lookup_reference', { source, input, allowOnce: true }),
  cancel: cancelCeline,
  ask: (request, history, time, selected, turnId) =>
    askCeline(request, history, time, selected?.kind === 'clip' ? selected.index : null,
      selected?.kind === 'audio' ? selected.index : null, turnId),
  preview: previewDraft, keep: keepDraft, step: onCelineStep, say: onCelineSay, setupPrefix: SETUP,
});

export const openPoppedConversation = () => createPoppedConversation(transport, crypto.randomUUID());
