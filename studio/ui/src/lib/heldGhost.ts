// A dragged caption or picture stays drawn after the drop until its edit is
// answered. Whatever the answer (applied, unchanged, failed), the copy is let
// go once it settles; `release` decides (by sequence) whether that copy is
// still the newest one.
export function releaseWhenSettled(answer: unknown, seq: number, release: (seq: number) => void): Promise<void> {
  return Promise.resolve(answer).then(() => {}, () => {}).finally(() => release(seq));
}
