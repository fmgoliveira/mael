/**
 * Every user-invokable command: the shortcut engine, the command palette and the cheat sheet read this one list,
 * so a command can never exist in one place and not the others.
 */
import * as actions from '../actions';
import { list } from '../list.svelte';
import { router } from '../router.svelte';
import { settings, type KeyPreset } from '../settings.svelte';
import { mail } from '../sync/mail.svelte';
import { toasts } from '../toast.svelte';
import { openSearch } from '../search/search.svelte';
import { isBundleKey } from '../store/smart';
import { ui } from '../ui.svelte';
import { calendar } from '../calendar/calendar.svelte';
import type { IconName } from '../components/icons';

export type Group = 'Actions' | 'Compose' | 'Navigate' | 'Go to' | 'Interface';

export interface Command {
  id: string;
  title: string;
  group: Group;
  icon?: IconName;
  /** Shortcut specs (see parser.ts) per preset; `default` applies to presets that do not override it. */
  keys: { default?: string[] } & Partial<Record<KeyPreset, string[]>>;
  /** Needs a conversation (cursor, selection or open thread) to act on. */
  needsThread?: boolean;
  /** Shortcut works while a text field has focus (only modifier combos should). */
  inText?: boolean;
  run: () => void | Promise<void>;
}

/** The shortcut specs of `c` under `preset`. */
export function keysFor(c: Command, preset: KeyPreset): string[] {
  return c.keys[preset] ?? c.keys.default ?? [];
}

const here = () => (router.route.name === 'mail' ? router.route : null);

function open(threadId: string | null): void {
  if (isBundleKey(threadId)) {
    ui.toggleBundle(threadId!);
    return;
  }
  const r = here();
  if (r) router.go({ name: 'mail', view: r.view, threadId });
}

/** Moves the cursor; when a conversation is open the reader follows, like Spark. */
function step(delta: number): void {
  const id = list.move(delta);
  if (id && !isBundleKey(id) && here()?.threadId) open(id);
}

async function replyTo(kind: 'reply' | 'reply_all' | 'forward'): Promise<void> {
  const r = here();
  const threadId = r?.threadId ?? list.targets()[0];
  if (!threadId) return;
  const messages = await mail.messagesOf(threadId);
  const m = messages.at(-1);
  if (m) ui.compose({ kind, threadId, messageId: m.id });
}

function go(view: string): () => void {
  return () => router.go({ name: 'mail', view, threadId: null });
}

/** Escape peels one layer: the find bar, the selection, then the open conversation. */
function back(): void {
  if (ui.find.open) ui.closeFind();
  else if (list.selected.length) list.clearSelection();
  else if (here()?.threadId) open(null);
}

export const commands: Command[] = [
  {
    id: 'compose',
    title: 'New message',
    group: 'Compose',
    icon: 'pencil',
    keys: { default: ['c'] },
    run: () => ui.compose(),
  },
  {
    id: 'reply',
    title: 'Reply',
    group: 'Compose',
    icon: 'reply',
    needsThread: true,
    keys: { default: ['r'] },
    run: () => replyTo('reply'),
  },
  {
    id: 'reply_all',
    title: 'Reply all',
    group: 'Compose',
    icon: 'reply',
    needsThread: true,
    keys: { default: ['a'], gmail: ['Shift+a'] },
    run: () => replyTo('reply_all'),
  },
  {
    id: 'forward',
    title: 'Forward',
    group: 'Compose',
    icon: 'forward',
    needsThread: true,
    keys: { default: ['f'] },
    run: () => replyTo('forward'),
  },

  {
    id: 'done',
    title: 'Mark as done',
    group: 'Actions',
    icon: 'check-circle',
    needsThread: true,
    keys: { default: ['e'] },
    run: () => actions.done(),
  },
  {
    id: 'not_done',
    title: 'Mark as not done',
    group: 'Actions',
    icon: 'inbox',
    needsThread: true,
    keys: { default: ['Shift+e'], gmail: ['Shift+e'] },
    run: () => actions.notDone(),
  },
  {
    id: 'pin',
    title: 'Pin or unpin',
    group: 'Actions',
    icon: 'pin',
    needsThread: true,
    keys: { default: ['p'], gmail: ['s'] },
    run: () => actions.pin(),
  },
  {
    id: 'trash',
    title: 'Delete',
    group: 'Actions',
    icon: 'trash',
    needsThread: true,
    keys: { default: ['Delete', '#'], gmail: ['#'] },
    run: () => actions.trash(),
  },
  {
    id: 'toggle_read',
    title: 'Mark as read or unread',
    group: 'Actions',
    icon: 'eye',
    needsThread: true,
    keys: { default: ['u'], gmail: ['Shift+u', 'Shift+i'] },
    run: () => actions.markRead(),
  },
  {
    id: 'label',
    title: 'Label…',
    group: 'Actions',
    icon: 'tag',
    needsThread: true,
    keys: { default: ['l'] },
    run: () => ui.openPicker('label', list.targets()),
  },
  {
    id: 'move',
    title: 'Move to…',
    group: 'Actions',
    icon: 'folder',
    needsThread: true,
    keys: { default: ['v'] },
    run: () => ui.openPicker('move', list.targets()),
  },
  {
    id: 'note',
    title: 'Add private note',
    group: 'Actions',
    icon: 'note',
    needsThread: true,
    keys: { default: [] },
    run: () => {
      const id = here()?.threadId ?? list.targets()[0];
      if (!id) return;
      if (!here()?.threadId) open(id);
      ui.noteRequest = { id };
    },
  },
  {
    id: 'snooze',
    title: 'Snooze…',
    group: 'Actions',
    icon: 'clock',
    needsThread: true,
    keys: { default: ['s'], gmail: ['b'] },
    run: () => ui.openSnooze(list.targets()),
  },
  {
    id: 'undo',
    title: 'Undo',
    group: 'Actions',
    icon: 'undo',
    keys: { default: ['z'] },
    run: () => {
      toasts.undoLatest();
    },
  },

  {
    id: 'next',
    title: 'Next conversation',
    group: 'Navigate',
    keys: { default: ['j'] },
    run: () => step(1),
  },
  {
    id: 'prev',
    title: 'Previous conversation',
    group: 'Navigate',
    keys: { default: ['k'] },
    run: () => step(-1),
  },
  {
    id: 'open',
    title: 'Open conversation',
    group: 'Navigate',
    keys: { default: ['o'] },
    run: () => open(list.current),
  },
  {
    id: 'select',
    title: 'Select conversation',
    group: 'Navigate',
    keys: { default: ['x'] },
    run: () => {
      if (list.current) list.toggle(list.current);
    },
  },
  {
    id: 'select_all',
    title: 'Select all',
    group: 'Navigate',
    keys: { default: ['Ctrl+a'] },
    run: () => list.selectAll(),
  },
  {
    id: 'back',
    title: 'Back to list',
    group: 'Navigate',
    keys: { default: ['Escape'] },
    run: back,
  },

  {
    id: 'go_inbox',
    title: 'Go to All inboxes',
    group: 'Go to',
    icon: 'inbox',
    keys: { default: ['g i'] },
    run: go('all_inboxes'),
  },
  {
    id: 'go_drafts',
    title: 'Go to Drafts',
    group: 'Go to',
    icon: 'file',
    keys: { default: ['g d'] },
    run: go('drafts'),
  },
  {
    id: 'go_pinned',
    title: 'Go to Pinned',
    group: 'Go to',
    icon: 'pin',
    keys: { default: ['g p'] },
    run: go('pinned'),
  },
  {
    id: 'go_sent',
    title: 'Go to Sent',
    group: 'Go to',
    icon: 'send',
    keys: { default: ['g s'] },
    run: go('sent'),
  },
  {
    id: 'go_done',
    title: 'Go to Done',
    group: 'Go to',
    icon: 'check-circle',
    keys: { default: ['g e'] },
    run: go('done'),
  },
  {
    id: 'go_settings',
    title: 'Open settings',
    group: 'Go to',
    icon: 'sliders',
    keys: { default: ['g ,'] },
    run: () => router.go({ name: 'settings', section: 'accounts' }),
  },

  {
    id: 'palette',
    title: 'Command palette',
    group: 'Interface',
    icon: 'command',
    inText: true,
    keys: { default: ['Ctrl+k'] },
    run: () => ui.openPalette(),
  },
  {
    id: 'search',
    title: 'Search',
    group: 'Interface',
    icon: 'search',
    keys: { default: ['/'] },
    run: () => openSearch(),
  },
  {
    id: 'find',
    title: 'Find in conversation, or search mail',
    group: 'Interface',
    icon: 'search',
    inText: true,
    keys: { default: ['Ctrl+f'] },
    // Inside a conversation it finds in that conversation; anywhere else it opens search.
    run: () => (ui.readers > 0 ? ui.openFind() : openSearch()),
  },
  {
    id: 'search_mail',
    title: 'Search mail',
    group: 'Interface',
    icon: 'search',
    inText: true,
    keys: { default: ['Ctrl+Shift+f'] },
    run: () => openSearch(),
  },
  {
    id: 'cheatsheet',
    title: 'Keyboard shortcuts',
    group: 'Interface',
    icon: 'command',
    keys: { default: ['?'] },
    run: () => {
      ui.cheatSheetOpen = true;
    },
  },
  {
    id: 'density',
    title: 'Cycle list density',
    group: 'Interface',
    icon: 'rows',
    inText: true,
    keys: { default: ['Ctrl+Shift+d'] },
    run: () => void settings.cycleDensity(),
  },
  {
    id: 'sidebar',
    title: 'Toggle sidebar',
    group: 'Interface',
    icon: 'menu',
    keys: { default: ['['] },
    run: () => ui.sidebarToggle(),
  },
  {
    id: 'agenda',
    title: 'Toggle agenda',
    group: 'Interface',
    icon: 'calendar',
    keys: {},
    run: () => {
      if (!calendar.enabled) {
        toasts.show(
          'No calendar yet. Reconnect a Google or Microsoft account in Settings → Accounts.',
        );
        return;
      }
      calendar.togglePanel();
    },
  },
];

export const byId = (id: string): Command | undefined => commands.find((c) => c.id === id);
