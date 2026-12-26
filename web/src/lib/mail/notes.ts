/** Longest private note the server keeps (characters). Keep in step with `MAX_NOTE_CHARS` in mael-store. */
export const MAX_NOTE_CHARS = 10_000;

/** The first non-empty line of a note, cut to `max` characters, for the collapsed card. */
export function notePreview(note: string | undefined, max = 80): string {
  const line = (note ?? '').split('\n').find((l) => l.trim()) ?? '';
  const t = line.trim();
  return t.length > max ? `${t.slice(0, max - 1)}…` : t;
}

/** True when saving `text` would change what the server holds (ignores surrounding whitespace). */
export function noteChanged(saved: string | undefined, text: string): boolean {
  return (saved ?? '').trim() !== text.trim();
}
