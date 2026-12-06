import { list } from '../list.svelte';
import { settings, type KeyPreset } from '../settings.svelte';
import { ui } from '../ui.svelte';
import { commands, keysFor, type Command } from './commands';
import { SequenceMatcher, tokenOf } from './parser';

/** Elements where typing must never trigger a shortcut. */
export function isTextTarget(t: EventTarget | null): boolean {
  if (!(t instanceof Element)) return false;
  if (
    t.closest(
      'input, textarea, select, [contenteditable=""], [contenteditable="true"], [role=textbox], [role=combobox]',
    )
  )
    return true;
  // Anything inside a compose window counts as typing, even its buttons: `e` must not archive the thread behind it.
  return !!t.closest('[aria-label="Compose message"]');
}

function overlayOpen(): boolean {
  return ui.paletteOpen || ui.cheatSheetOpen || ui.picker !== null || ui.snoozing !== null;
}

interface Matchers {
  preset: KeyPreset;
  all: SequenceMatcher<Command>;
  text: SequenceMatcher<Command>;
}

let cache: Matchers | null = null;

function matchers(preset: KeyPreset): Matchers {
  if (cache?.preset === preset) return cache;
  const bindings = commands.map((c) => ({ specs: keysFor(c, preset), value: c }));
  cache = {
    preset,
    all: new SequenceMatcher(bindings),
    text: new SequenceMatcher(bindings.filter((b) => b.value.inText)),
  };
  return cache;
}

/**
 * Handles one key press. Returns true when it was a shortcut (the caller then prevents the default action).
 * Exported separately from `install` so tests can drive it without a DOM listener.
 */
export function handleKey(e: KeyboardEvent, now = e.timeStamp): boolean {
  if (e.defaultPrevented || e.isComposing) return false;
  const token = tokenOf(e);
  if (!token) return false;
  if (overlayOpen()) return false;
  const m = matchers(settings.value.keyPreset);
  const typing = isTextTarget(e.target);
  const matcher = typing ? m.text : m.all;
  // Abandon a half-typed sequence of the other matcher when focus moved between a field and the page.
  (typing ? m.all : m.text).reset();
  const r = matcher.feed(token, now);
  if (r.kind === 'none') return false;
  if (r.kind === 'pending') return true;
  const c = r.value;
  if (c.needsThread && !list.targets().length) return true;
  void c.run();
  return true;
}

/** Installs the global handler; returns the uninstaller. */
export function installKeys(target: Window = window): () => void {
  const on = (e: KeyboardEvent) => {
    if (handleKey(e)) e.preventDefault();
  };
  target.addEventListener('keydown', on);
  return () => target.removeEventListener('keydown', on);
}
