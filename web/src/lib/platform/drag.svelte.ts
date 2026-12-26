import { SvelteMap } from 'svelte/reactivity';
import { fetchAttachment } from '../mail/bodies';
import { toasts } from '../toast.svelte';
import { invoke, invokeRaw } from './tauri';

/** Files up to this size are fetched as soon as the pointer is over the chip. */
export const PREFETCH_MAX_BYTES = 25 * 1024 * 1024;

export type DragState = 'preparing' | 'ready' | 'error';

interface Deps {
  fetchBlob(messageId: string, attachmentId: string): Promise<Blob>;
  /** Hands the bytes to the shell, which writes them to a temp file and returns its path. */
  prepare(blob: Blob, messageId: string, attachmentId: string, filename: string): Promise<string>;
  /** Starts the OS drag of a prepared file. */
  start(path: string): Promise<void>;
}

const defaults: Deps = {
  fetchBlob: fetchAttachment,
  async prepare(blob, messageId, attachmentId, filename) {
    return invokeRaw<string>('drag_prepare', await blob.arrayBuffer(), {
      // Header values must be ASCII; the shell decodes them.
      'x-message': encodeURIComponent(messageId),
      'x-attachment': encodeURIComponent(attachmentId),
      'x-filename': encodeURIComponent(filename),
    });
  },
  start: (path) => invoke('drag_start', { path }),
};

/**
 * Dragging attachments out of the Windows app. The OS drag must start at once while the button is
 * still down, so the file is made ready beforehand (on hover for normal files, on the first press
 * for big ones). A drag that starts before the file is ready is cancelled, never waited for.
 */
export class AttachmentDrag {
  /** Per attachment id, for the chip's busy state. */
  state = $state<Record<string, DragState>>({});
  private paths = new SvelteMap<string, string>();
  private pending = new SvelteMap<string, Promise<void>>();
  private deps: Deps;

  constructor(deps: Partial<Deps> = {}) {
    this.deps = { ...defaults, ...deps };
  }

  /** Starts making the file ready (once). Resolves when it is, never rejects. */
  prepare(messageId: string, attachmentId: string, filename: string): Promise<void> {
    const key = attachmentId;
    if (this.paths.has(key)) return Promise.resolve();
    const running = this.pending.get(key);
    if (running) return running;
    this.state[key] = 'preparing';
    const p = this.deps
      .fetchBlob(messageId, attachmentId)
      .then((blob) => this.deps.prepare(blob, messageId, attachmentId, filename))
      .then((path) => {
        this.paths.set(key, path);
        this.state[key] = 'ready';
      })
      .catch(() => {
        this.state[key] = 'error';
      })
      .finally(() => this.pending.delete(key));
    this.pending.set(key, p);
    return p;
  }

  /** Pointer over the chip: small files are fetched ahead. */
  hover(messageId: string, attachmentId: string, filename: string, size: number): void {
    if (size <= PREFETCH_MAX_BYTES) void this.prepare(messageId, attachmentId, filename);
  }

  /** Pointer down on the chip: anything not fetched yet starts now (big files). */
  press(messageId: string, attachmentId: string, filename: string): void {
    void this.prepare(messageId, attachmentId, filename);
  }

  /** `dragstart`: always cancels the HTML drag; starts the OS one when the file is ready. */
  dragStart(e: DragEvent, messageId: string, attachmentId: string, filename: string): void {
    e.preventDefault();
    const path = this.paths.get(attachmentId);
    if (path) {
      void this.deps.start(path).catch(() => {
        // The file is gone (temp cleanup): forget it so the next hover fetches it again.
        this.paths.delete(attachmentId);
        delete this.state[attachmentId];
        toasts.show(`Could not drag ${filename}`, { tone: 'error' });
      });
      return;
    }
    if (this.state[attachmentId] === 'error') {
      delete this.state[attachmentId];
      toasts.show(`Could not get ${filename}`, { tone: 'error' });
      return;
    }
    // Not ready: keep fetching and ask to try again.
    void this.prepare(messageId, attachmentId, filename);
    toasts.show('Preparing file, try again');
  }
}

export const attachmentDrag = new AttachmentDrag();
