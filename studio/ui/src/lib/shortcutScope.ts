type Shortcut = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'isComposing'>;

// Called after the focused control's own handler, before the window shortcuts.
// For example, Alt+ArrowLeft belongs to a focused page tab, never to seeking.
export function keepLocal(e: Shortcut, keyboardButton: boolean): boolean {
  if (e.isComposing) return true;
  const key = e.key.toLowerCase();
  if (e.altKey) return key !== 'p' || e.ctrlKey || e.metaKey || e.shiftKey;
  if (e.metaKey) return key !== 'a' || e.ctrlKey || e.shiftKey;
  if (e.ctrlKey) {
    if (e.shiftKey) return key !== 's' && key !== 'z';
    return !['a', 'b', 'c', 'd', 'i', 'k', 'n', 'o', 's', 'v', 'y', 'z', ','].includes(key);
  }
  return key === ' ' && keyboardButton;
}

// While a dialog or a context menu is open, the editor's window shortcuts
// (Delete, S, Space, Ctrl+Z, arrows) stay off. The open menu or dialog
// handles its own keys, Escape included.
export function overlayOwnsKeys(open: { menu?: unknown; dialogs?: unknown[] }): boolean {
  return !!open.menu || !!open.dialogs?.some(Boolean);
}
