import { toasts } from '../toast.svelte';
import { invoke, invokeRaw } from './tauri';

/**
 * Saves a file in the Windows app. The webview has no download manager (a blob link does nothing),
 * so the shell writes it to the Downloads folder and the toast offers to show it there.
 */
export async function saveDownload(blob: Blob, filename: string): Promise<void> {
  try {
    const path = await invokeRaw<string>('save_download', await blob.arrayBuffer(), {
      // Header values must be ASCII; the shell decodes it.
      'x-filename': encodeURIComponent(filename),
    });
    toasts.show(`Saved ${filename} to Downloads`, {
      action: {
        label: 'Show',
        run: () => void invoke('reveal_in_folder', { path }).catch(() => {}),
      },
    });
  } catch (e) {
    console.error('save_download failed', e);
    toasts.show(`Could not save ${filename}`, { tone: 'error' });
  }
}

/**
 * Lets the person pick where an attachment goes. Browsers with the File System Access API show
 * their save dialog; the Windows app shows the system one; anything else falls back to `fallback`
 * (a plain download).
 */
export async function saveAs(
  blob: Blob,
  filename: string,
  fallback: () => void | Promise<void>,
  desktop: boolean,
): Promise<void> {
  if (desktop) {
    try {
      const path = await invokeRaw<string | null>('save_download_as', await blob.arrayBuffer(), {
        'x-filename': encodeURIComponent(filename),
      });
      if (path) toasts.show(`Saved ${filename}`);
    } catch (e) {
      console.error('save_download_as failed', e);
      toasts.show(`Could not save ${filename}`, { tone: 'error' });
    }
    return;
  }
  const picker = (
    window as unknown as {
      showSaveFilePicker?: (o: { suggestedName: string }) => Promise<{
        createWritable(): Promise<{ write(b: Blob): Promise<void>; close(): Promise<void> }>;
      }>;
    }
  ).showSaveFilePicker;
  if (!picker) {
    await fallback();
    return;
  }
  try {
    const handle = await picker.call(window, { suggestedName: filename });
    const w = await handle.createWritable();
    await w.write(blob);
    await w.close();
    toasts.show(`Saved ${filename}`);
  } catch (e) {
    if ((e as DOMException)?.name === 'AbortError') return; // the person cancelled
    toasts.show(`Could not save ${filename}`, { tone: 'error' });
  }
}
