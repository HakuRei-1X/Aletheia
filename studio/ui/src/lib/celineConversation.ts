import {
  askCeline, emitAll, keepDraft, listenAll, onCelineSay, onCelineStep, previewDraft, SETUP,
} from './api';
import { createEditorConversation, createPoppedConversation } from './conversation';

const transport = { listen: listenAll, emit: emitAll };

export const editorConversation = createEditorConversation(transport, {
  ask: (request, history, time, selected) =>
    askCeline(request, history, time, selected?.kind === 'clip' ? selected.index : null,
      selected?.kind === 'audio' ? selected.index : null),
  preview: previewDraft, keep: keepDraft, step: onCelineStep, say: onCelineSay, setupPrefix: SETUP,
});

export const openPoppedConversation = () => createPoppedConversation(transport, crypto.randomUUID());
