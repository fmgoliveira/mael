import { beforeEach, describe, expect, it, vi } from 'vitest';
import { PREFETCH_MAX_BYTES, AttachmentDrag } from './drag.svelte';
import { toasts } from '../toast.svelte';

function setup(opts: { fail?: boolean } = {}) {
  const fetchBlob = vi.fn(async () => {
    if (opts.fail) throw new Error('provider down');
    return new Blob(['x']);
  });
  const prepare = vi.fn(async () => 'C:\\tmp\\mael-drag\\m\\a\\f.pdf');
  const start = vi.fn(async () => {});
  return { d: new AttachmentDrag({ fetchBlob, prepare, start }), fetchBlob, prepare, start };
}
const ev = () =>
  ({ preventDefault: vi.fn() }) as unknown as DragEvent & { preventDefault: () => void };

describe('dragging attachments out', () => {
  beforeEach(() => (toasts.items = []));

  it('starts the OS drag once the file is ready, and cancels the HTML drag', async () => {
    const { d, start } = setup();
    d.hover('m', 'a', 'f.pdf', 1000);
    await d.prepare('m', 'a', 'f.pdf');
    const e = ev();
    d.dragStart(e, 'm', 'a', 'f.pdf');
    expect(e.preventDefault).toHaveBeenCalled();
    expect(start).toHaveBeenCalledWith('C:\\tmp\\mael-drag\\m\\a\\f.pdf');
  });

  it('never waits: an unready file cancels the drag and asks to try again', async () => {
    const { d, start, fetchBlob } = setup();
    const e = ev();
    d.dragStart(e, 'm', 'a', 'f.pdf');
    expect(e.preventDefault).toHaveBeenCalled();
    expect(start).not.toHaveBeenCalled();
    expect(toasts.items.at(-1)?.message).toBe('Preparing file, try again');
    expect(fetchBlob).toHaveBeenCalledTimes(1); // the download keeps going
    await d.prepare('m', 'a', 'f.pdf');
    expect(d.state['a']).toBe('ready');
  });

  it('prefetches only small files on hover; a press fetches big ones', async () => {
    const { d, fetchBlob } = setup();
    d.hover('m', 'big', 'big.zip', PREFETCH_MAX_BYTES + 1);
    expect(fetchBlob).not.toHaveBeenCalled();
    d.press('m', 'big', 'big.zip');
    expect(fetchBlob).toHaveBeenCalledTimes(1);
    expect(d.state['big']).toBe('preparing');
  });

  it('fetches a file once however often the pointer enters', async () => {
    const { d, fetchBlob } = setup();
    d.hover('m', 'a', 'f.pdf', 10);
    d.hover('m', 'a', 'f.pdf', 10);
    await d.prepare('m', 'a', 'f.pdf');
    d.hover('m', 'a', 'f.pdf', 10);
    expect(fetchBlob).toHaveBeenCalledTimes(1);
  });

  it('shows an error toast when the provider fetch failed', async () => {
    const { d, start } = setup({ fail: true });
    await d.prepare('m', 'a', 'f.pdf');
    expect(d.state['a']).toBe('error');
    d.dragStart(ev(), 'm', 'a', 'f.pdf');
    expect(start).not.toHaveBeenCalled();
    expect(toasts.items.at(-1)?.tone).toBe('error');
  });
});
