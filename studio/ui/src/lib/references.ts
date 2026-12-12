export type Source = 'wiki' | 'web' | 'link';
export type Lookup = { source: Source; input: string };
export type Reference = { title: string; url: string; excerpt: string };

// Detect explicit user requests only. This produces a dialog, never a network call.
export function referenceIntent(text: string): Lookup | null {
  const link = text.match(/\b(?:https?:\/\/|www\.)[^\s<>"']+/i);
  if (link) {
    const value = link[0].replace(/[.,;!?]+$/, '');
    return { source: 'link', input: /^www\./i.test(value) ? 'https://' + value : value };
  }
  const match = text.trim().match(/^(?:(?:can|could|would) you\s+)?(?:please\s+)?(?:\/(?:web|search|ref)\b|(?:search|check|browse)\s+(?:the\s+)?(?:internet|web|online|wikipedia|references?)\b|look up\b|(?:find|show me|search for)\s+(?:some\s+)?(?:online\s+)?references?\b)\s*(?:for\s+|on\s+|:\s*)?(.*)$/i);
  return match ? { source: /\bwikipedia\b/i.test(text) ? 'wiki' : 'web', input: match[1].trim() } : null;
}
