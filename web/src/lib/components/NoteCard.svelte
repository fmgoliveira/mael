<script lang="ts">
  import { untrack } from 'svelte';
  import * as actions from '../actions';
  import { MAX_NOTE_CHARS, noteChanged, notePreview } from '../mail/notes';
  import Icon from './Icon.svelte';

  let {
    threadId,
    note,
    focusTick = 0,
    onempty,
  }: {
    threadId: string;
    note: string | undefined;
    /** Goes up when the card is asked to open and take focus ("Add private note"). */
    focusTick?: number;
    /** The note was left empty, so the card can go away again. */
    onempty?: () => void;
  } = $props();

  let text = $state(untrack(() => note ?? ''));
  let open = $state(true);
  let focused = $state(false);
  let box: HTMLTextAreaElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** What the last save sent, so a quiet repeat is not sent twice. */
  let sent = untrack(() => note);

  // Another device edited the note: show it unless this one is being typed in.
  $effect(() => {
    const incoming = note ?? '';
    if (!focused && !timer && noteChanged(incoming, text)) {
      text = incoming;
      sent = note;
    }
  });

  function save() {
    clearTimeout(timer);
    timer = undefined;
    if (!noteChanged(sent, text)) return;
    sent = text.trim() || undefined;
    void actions.setNote(threadId, text);
  }

  function edited() {
    clearTimeout(timer);
    timer = setTimeout(save, 600);
  }

  // Leaving the conversation never loses a half-typed note.
  $effect(() => () => save());

  // "Add private note" opens the card and focuses it (also when the card has just appeared).
  $effect(() => {
    if (focusTick <= 0) return;
    open = true;
    queueMicrotask(() => box?.focus());
  });

  const preview = $derived(notePreview(text));
</script>

<section class="note" aria-label="Private note">
  <button
    class="head"
    aria-expanded={open}
    onclick={() => {
      open = !open;
      if (open) queueMicrotask(() => box?.focus());
    }}
  >
    <Icon name="lock" size={14} />
    <span class="title">Private note</span>
    {#if !open}
      <span class="preview">{preview || 'Add a note. Only you see it.'}</span>
    {/if}
    <Icon name={open ? 'chevron-up' : 'chevron-down'} size={14} />
  </button>
  {#if open}
    <textarea
      bind:this={box}
      bind:value={text}
      maxlength={MAX_NOTE_CHARS}
      rows="3"
      placeholder="Only you see this. It never leaves your server and is not sent to anyone."
      aria-label="Private note"
      oninput={edited}
      onfocus={() => (focused = true)}
      onblur={() => {
        focused = false;
        save();
        if (!text.trim()) onempty?.();
      }}></textarea>
    {#if text.length > MAX_NOTE_CHARS - 500}
      <p class="count">{text.length} / {MAX_NOTE_CHARS}</p>
    {/if}
  {/if}
</section>

<style>
  .note {
    margin: var(--space-3) 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--snooze-soft);
    color: var(--ink);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    min-height: 44px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-lg);
    background: none;
    color: var(--ink-muted);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .head:focus-visible,
  textarea:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .title {
    font-weight: 600;
    color: var(--ink);
  }
  .preview {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .head > :global(svg:last-child) {
    margin-left: auto;
  }
  textarea {
    display: block;
    box-sizing: border-box;
    width: calc(100% - 2 * var(--space-3));
    min-height: 88px;
    margin: 0 var(--space-3) var(--space-3);
    padding: var(--space-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--bg-raised);
    color: var(--ink);
    font: inherit;
    resize: vertical;
  }
  .count {
    margin: 0 var(--space-3) var(--space-2);
    color: var(--ink-subtle);
    font-size: 12px;
    text-align: right;
  }
</style>
