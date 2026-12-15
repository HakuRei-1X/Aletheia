// A slow request (beat detection, Whisper captions, an import, a lyric
// replacement) may answer after another project was opened. Its answer may
// only replace the open project when that is still the project the request
// started on, and only when it is not older than what is shown — the same
// rule live edits follow.
type Stamp = { session_id: number; revision: number };

/** `session` is the open project's session when the request started (null when none was open). */
export function acceptsUpdate(session: number | null | undefined, current: Stamp | null | undefined, next: Stamp | null | undefined): boolean {
  if (!next) return false;
  // Started with nothing open (for example files dropped on the start
  // screen): accept only if nothing else was opened meanwhile.
  if (session === null || session === undefined) return !current;
  return !!current && current.session_id === session && next.session_id === session && next.revision >= current.revision;
}
