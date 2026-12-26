/** Copies text to the clipboard. Returns whether it worked. */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

/** Toast text for a desktop notification about mail that carries a one-time code. */
export function toastBodyWithCode(subject: string, code: string | null | undefined): string {
  return code ? `Code ${code} · ${subject}` : subject;
}
