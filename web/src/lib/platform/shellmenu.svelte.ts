/**
 * The right-click menu of the Windows app. The webview's own menu (Back, Refresh, Save as, Print,
 * More tools) means nothing in a mail client, so it is suppressed and replaced by a themed one for
 * the few places where a menu helps: links, selected text and text fields. Components with their
 * own menu (the conversation list) call `preventDefault` first and are left alone.
 * Shift + right-click keeps the native menu in dev builds so Inspect stays reachable.
 */
import type { MenuItem } from '../components/ContextMenu.svelte';
import { isDesktop, openExternal } from './index';

class ShellMenu {
  state = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  /** Opens the menu with items a component built itself (also used in the browser). */
  open(x: number, y: number, items: MenuItem[]): void {
    this.state = { x, y, items };
  }

  close(): void {
    this.state = null;
  }

  /** Handles a `contextmenu` event from the page or, with `frame`, from inside the reader iframe. */
  handle = (e: MouseEvent, frame?: DOMRect): void => {
    if (!isDesktop() || e.defaultPrevented) return;
    if (import.meta.env.DEV && e.shiftKey) return;
    e.preventDefault();
    const target = e.target as Element | null;
    const doc = target?.ownerDocument ?? document;
    const link = target?.closest?.('a[href]') as HTMLAnchorElement | null;
    const field = target?.closest?.('input, textarea, [contenteditable="true"]') as
      HTMLInputElement | HTMLTextAreaElement | HTMLElement | null;
    const selected = (doc.getSelection()?.toString() ?? '') || fieldSelection(field);
    const items: MenuItem[] = [];

    if (link && /^(https?:|mailto:)/i.test(link.getAttribute('href') ?? '')) {
      const href = link.href;
      items.push(
        { label: 'Open link', icon: 'external-link', run: () => openExternal(href) },
        { label: 'Copy link address', run: () => void copy(href) },
      );
    }
    if (field) {
      const editable =
        !(field as HTMLInputElement).readOnly && !(field as HTMLInputElement).disabled;
      if (items.length) items.push({ separator: true });
      items.push(
        {
          label: 'Cut',
          shortcut: 'Ctrl+X',
          disabled: !editable || !selected,
          run: () => {
            field.focus();
            doc.execCommand('cut');
          },
        },
        { label: 'Copy', shortcut: 'Ctrl+C', disabled: !selected, run: () => void copy(selected) },
        {
          label: 'Paste',
          shortcut: 'Ctrl+V',
          disabled: !editable,
          run: () => void paste(field, doc),
        },
        {
          label: 'Select all',
          shortcut: 'Ctrl+A',
          run: () => {
            field.focus();
            doc.execCommand('selectAll');
          },
        },
      );
    } else if (selected) {
      if (items.length) items.push({ separator: true });
      items.push({ label: 'Copy', shortcut: 'Ctrl+C', run: () => void copy(selected) });
    }
    if (!items.length) return;
    this.state = { x: e.clientX + (frame?.left ?? 0), y: e.clientY + (frame?.top ?? 0), items };
  };
}

function fieldSelection(el: Element | null): string {
  const f = el as HTMLInputElement | null;
  if (!f || typeof f.selectionStart !== 'number') return '';
  return f.value.slice(f.selectionStart, f.selectionEnd ?? f.selectionStart);
}

async function copy(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    /* clipboard refused: nothing to fall back to */
  }
}

async function paste(field: HTMLElement, doc: Document): Promise<void> {
  try {
    const text = await navigator.clipboard.readText();
    field.focus();
    doc.execCommand('insertText', false, text);
  } catch {
    /* clipboard refused */
  }
}

export const shellMenu = new ShellMenu();
