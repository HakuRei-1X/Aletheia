import type { Message } from './conversation';

export const reasons = ['Harmful response', 'Unintended edit', 'Privacy concern', 'Other safety concern'] as const;
export type Reason = typeof reasons[number];

// Explicit allowlist. Neither the message nor its drafts are serialized.
export function makeReport(version: string, category: Reason, message: Message, preview: number | null, note: string) {
  const context = message.error ? 'Error'
    : message.drafts?.some(d => d.id === message.kept) ? 'Kept draft'
    : message.drafts?.some(d => d.id === preview) ? 'Preview'
    : message.drafts?.length ? 'Draft' : 'Reply';
  return { version, category, context, note: note.trim().slice(0, 1200) };
}

export function reportText(report: ReturnType<typeof makeReport>) {
  return ['Sl-Envy Studio ' + report.version + ' · Céline safety report',
    report.category + ' · ' + report.context, report.note].filter(Boolean).join('\n');
}
