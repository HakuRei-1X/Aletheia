export const lengthFilters = [
  ['any', 'Any length'], ['short', 'Under 30 sec'], ['medium', '30 sec – 1 min'],
  ['long', '1 – 2 min'], ['extended', 'Over 2 min'],
] as const;

export type LengthFilter = typeof lengthFilters[number][0];

export function matchesLength(filter: LengthFilter, seconds: number | null | undefined): boolean {
  if (filter === 'any') return true;
  if (seconds == null) return false;
  if (filter === 'short') return seconds < 30;
  if (filter === 'medium') return seconds >= 30 && seconds < 60;
  if (filter === 'long') return seconds >= 60 && seconds <= 121;
  return seconds > 121;
}
