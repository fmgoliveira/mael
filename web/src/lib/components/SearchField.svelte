<script lang="ts">
  /** Search box: complete operators (`from:ann`) turn into chips; recent searches and contacts suggest. */
  import { api } from '../api';
  import type { ContactSuggestions } from '../proto/ContactSuggestions';
  import { recentSearches, rememberSearch } from '../search/recent';
  import { isOperator, joinQuery, splitQuery } from '../search/tokens';
  import { operatorAt, operatorNameAt, operatorNames, valueSuggestions } from '../search/suggest';
  import { mail } from '../sync/mail.svelte';
  import Icon from './Icon.svelte';

  type Props = {
    /** The query of the route. Only a value that differs from what this field last reported replaces the box. */
    value: string;
    /** The query changed (after a short pause while typing). */
    oncommit: (q: string) => void;
    onescape?: () => void;
  };
  let { value, oncommit, onescape }: Props = $props();

  let chips = $state<string[]>([]);
  let text = $state('');
  let focused = $state(false);
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let reported: string | null = null;
  let people = $state.raw<{ name: string | null; email: string }[]>([]);
  let recents = $state.raw<string[]>(recentSearches());

  /** Puts the cursor in the box. */
  export function focus(): void {
    input?.focus();
  }
  /** The query as it stands now. */
  export function current(): string {
    return joinQuery(chips, text);
  }

  // A different query from outside (back button, a link, a saved view) replaces the box.
  $effect(() => {
    if (value !== reported) {
      reported = value;
      const s = splitQuery(value);
      chips = s.chips;
      text = s.text;
    }
  });

  function report(now = false) {
    clearTimeout(timer);
    const send = () => {
      reported = joinQuery(chips, text);
      oncommit(reported);
    };
    if (now) send();
    else timer = setTimeout(send, 250);
  }

  function addChip(token: string) {
    chips = [...chips, token];
    report();
  }

  // --- suggestions ---
  /** The operator being typed (`is:un`), or a word that starts one (`ha`). */
  const at = $derived(operatorAt(text));
  const nameAt = $derived(at ? null : operatorNameAt(text));
  /** Arrow keys were used: Enter then takes the highlighted operator name instead of searching. */
  let navigated = $state(false);
  $effect(() => {
    const a = at;
    if (!focused || !a || (a.op !== 'from' && a.op !== 'to') || !a.q) {
      people = [];
      return;
    }
    const t = setTimeout(async () => {
      try {
        const r = await api.get<ContactSuggestions>(
          `/contacts/suggest?q=${encodeURIComponent(a.q)}&limit=5`,
        );
        people = r.suggestions;
      } catch {
        people = [];
      }
    }, 90);
    return () => clearTimeout(t);
  });
  type Option = {
    kind: 'value' | 'name' | 'recent';
    label: string;
    sub?: string;
    pick: () => void;
  };
  const options = $derived.by((): Option[] => {
    if (!focused) return [];
    // Captured: `at` is derived from `text`, so it is gone as soon as `pick` clears the operator.
    const a = at;
    if (a) {
      const take = (token: string) => () => {
        text = text.slice(0, a.start).trim();
        addChip(token);
        active = 0;
        input?.focus();
      };
      if (a.op === 'from' || a.op === 'to')
        return people.map((p) => ({
          kind: 'value',
          label: p.name || p.email,
          sub: p.name ? p.email : undefined,
          pick: take(`${a.neg}${a.op}:${p.email}`),
        }));
      return valueSuggestions(
        a.op,
        a.q,
        { mailboxes: mail.mailboxes, accounts: mail.accounts, now: Date.now() },
        a.neg,
      ).map((v) => ({ kind: 'value', label: v.label, sub: v.sub, pick: take(v.token) }));
    }
    const n = nameAt;
    if (n)
      return operatorNames(n.word).map((o) => ({
        kind: 'name',
        label: o.token,
        sub: o.hint,
        pick: () => {
          text = text.slice(0, n.start) + o.token;
          active = 0;
          navigated = false;
          input?.focus();
          queueMicrotask(() => input?.setSelectionRange(text.length, text.length));
        },
      }));
    if (!text.trim() && !chips.length)
      return recents.map((r) => ({
        kind: 'recent',
        label: r,
        pick: () => {
          const s = splitQuery(r);
          chips = s.chips;
          text = s.text;
          report(true);
        },
      }));
    return [];
  });
  $effect(() => {
    void options.length;
    active = 0;
  });
  // A long list scrolls: keep the highlighted row in view while stepping with the arrows.
  let pop: HTMLUListElement | undefined = $state();
  $effect(() => {
    void active;
    pop?.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  });

  function onkeydown(e: KeyboardEvent) {
    const kind = options[0]?.kind;
    if (e.key === 'ArrowDown' && options.length) {
      e.preventDefault();
      navigated = true;
      active = (active + 1) % options.length;
    } else if (e.key === 'ArrowUp' && options.length) {
      e.preventDefault();
      navigated = true;
      active = (active - 1 + options.length) % options.length;
    } else if (
      options.length &&
      (kind === 'value'
        ? e.key === 'Enter' || e.key === 'Tab'
        : kind === 'name' && (e.key === 'Tab' || (e.key === 'Enter' && navigated)))
    ) {
      // A value (contact, folder, is:unread…) or, by Tab or a chosen row, an operator name.
      e.preventDefault();
      options[active]?.pick();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const w = text.trim();
      if (isOperator(w)) {
        text = '';
        addChip(w);
      }
      report(true);
      rememberSearch(joinQuery(chips, text));
      recents = recentSearches();
    } else if (e.key === ' ' && isOperator(text.trim()) && input?.selectionStart === text.length) {
      // A finished operator becomes a chip; the cursor stays in the box for what comes next.
      e.preventDefault();
      const w = text.trim();
      text = '';
      addChip(w);
    } else if (
      e.key === 'Backspace' &&
      chips.length &&
      input?.selectionStart === 0 &&
      input.selectionEnd === 0
    ) {
      // Back into the last chip to edit it.
      e.preventDefault();
      const last = chips[chips.length - 1]!;
      chips = chips.slice(0, -1);
      text = last + (text ? ' ' + text : '');
      queueMicrotask(() => input?.setSelectionRange(last.length, last.length));
      report();
    } else if (e.key === 'Escape') {
      onescape?.();
    }
  }

  function oninput(e: Event & { currentTarget: HTMLInputElement }) {
    text = e.currentTarget.value;
    navigated = false;
    report();
  }

  function editChip(i: number) {
    const c = chips[i]!;
    chips = chips.filter((_, j) => j !== i);
    text = (text ? text + ' ' : '') + c;
    report();
    input?.focus();
  }
  function dropChip(i: number) {
    chips = chips.filter((_, j) => j !== i);
    report();
    input?.focus();
  }
  const split = (c: string) => {
    const i = c.indexOf(':');
    return [c.slice(0, i + 1), c.slice(i + 1)] as const;
  };
</script>

<div class="field" class:focused role="search">
  <Icon name="search" size={16} />
  <div class="chips">
    {#each chips as c, i (c + i)}
      {@const [k, v] = split(c)}
      <span class="chip">
        <button type="button" class="body" onclick={() => editChip(i)} aria-label="Edit {c}">
          <span class="k">{k}</span>{v}
        </button>
        <button type="button" class="x" onclick={() => dropChip(i)} aria-label="Remove {c}">
          <Icon name="x" size={10} />
        </button>
      </span>
    {/each}
    <input
      bind:this={input}
      type="search"
      value={text}
      placeholder={chips.length ? '' : 'Search mail: from:ann has:attachment after:2026-01-01'}
      aria-label="Search mail"
      spellcheck="false"
      autocomplete="off"
      {oninput}
      {onkeydown}
      onfocus={() => {
        focused = true;
        recents = recentSearches();
      }}
      onblur={() => {
        // Let a click on a suggestion land first.
        // Focus may already be back (a chip's buttons hand it back to the box).
        setTimeout(() => (focused = document.activeElement === input), 120);
        const w = text.trim();
        if (isOperator(w)) {
          text = '';
          addChip(w);
        }
        if (joinQuery(chips, text)) rememberSearch(joinQuery(chips, text));
      }}
    />
  </div>
  {#if options.length}
    <ul class="pop" bind:this={pop} role="listbox" aria-label="Suggestions">
      {#each options as o, i (o.label + i)}
        <li role="option" aria-selected={i === active}>
          <button
            type="button"
            class:on={i === active}
            onmousedown={(e) => e.preventDefault()}
            onclick={o.pick}
          >
            {#if o.kind === 'recent'}<Icon name="clock" size={13} />{/if}
            <span class:op={o.kind === 'name'}>{o.label}</span>{#if o.sub}<small>
                {o.sub}
              </small>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .field {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 34px;
    padding: 0 var(--space-3);
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background: var(--bg-inset);
    color: var(--ink-subtle);
  }
  .field.focused {
    border-color: var(--accent);
    background: var(--bg);
  }
  .chips {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    padding: 3px 0;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    height: 22px;
    border-radius: var(--radius-xs);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .chip button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .body {
    padding: 0 2px 0 var(--space-2);
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .k {
    opacity: 0.7;
  }
  .x {
    display: inline-flex;
    align-items: center;
    height: 100%;
    padding: 0 var(--space-1);
    border-radius: 0 var(--radius-xs) var(--radius-xs) 0;
    opacity: 0.7;
  }
  .x:hover {
    opacity: 1;
    background: var(--hover-fill);
  }
  /* The wrapper carries the focus ring; the global `.field input` styles must not draw a second one. */
  .field input:hover,
  .field input:focus-visible {
    border: 0;
    background: none;
    box-shadow: none;
    outline: 0;
  }
  input {
    flex: 1;
    min-width: 8ch;
    height: 28px;
    padding: 0;
    border: 0;
    outline: 0;
    background: none;
    color: var(--ink);
    font: inherit;
    font-size: 14px;
  }
  .pop {
    position: absolute;
    z-index: 30;
    top: calc(100% + var(--space-1));
    left: 0;
    right: 0;
    max-height: min(360px, 60vh);
    overflow-y: auto;
    margin: 0;
    padding: var(--space-1);
    list-style: none;
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
  }
  .pop button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-1) var(--space-3);
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .pop button.on,
  .pop button:hover {
    background: var(--bg-hover);
  }
  small {
    color: var(--ink-subtle);
  }
  .op {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--accent-ink);
  }
</style>
