<script lang="ts">
  import type { Address } from '../proto/Address';
  import { mail } from '../sync/mail.svelte';
  import { buildContacts, parseAddresses, suggest } from '../compose/contacts';
  import { pillLabel } from '../compose/recipients';
  import { api } from '../api';
  import type { ContactSuggestions } from '../proto/ContactSuggestions';
  import Icon from './Icon.svelte';

  type Props = {
    label: string;
    value: Address[];
    onchange: (next: Address[]) => void;
    autofocus?: boolean;
  };
  let { label, value, onchange, autofocus = false }: Props = $props();

  let text = $state('');
  let active = $state(0);
  let focused = $state(false);
  let input: HTMLInputElement | undefined = $state();
  const listId = `rf-${Math.random().toString(36).slice(2)}`;

  // Built lazily on first focus: it walks every synced thread.
  let contacts = $state.raw<ReturnType<typeof buildContacts>>([]);
  let built = false;
  function ensureContacts() {
    if (built) return;
    built = true;
    contacts = buildContacts(mail.threads, mail.own);
  }

  const taken = $derived(new Set(value.map((a) => a.email.toLowerCase())));
  // The server ranks every address you have written to or heard from; the synced threads are
  // the fallback while it answers (or when offline).
  let remote = $state.raw<{ name: string | null; email: string }[]>([]);
  let asked = 0;
  $effect(() => {
    const q = text.trim();
    if (!focused || !q) {
      remote = [];
      return;
    }
    const n = ++asked;
    const t = setTimeout(async () => {
      try {
        const r = await api.get<ContactSuggestions>(
          `/contacts/suggest?q=${encodeURIComponent(q)}&limit=6`,
        );
        if (n === asked) remote = r.suggestions;
      } catch {
        if (n === asked) remote = [];
      }
    }, 90);
    return () => clearTimeout(t);
  });
  const options = $derived.by(() => {
    if (!focused) return [];
    const local = suggest(contacts, text, taken);
    const all = [...remote, ...local].filter((c) => !taken.has(c.email.toLowerCase()));
    return all
      .filter((c, i) => all.findIndex((x) => x.email.toLowerCase() === c.email.toLowerCase()) === i)
      .slice(0, 6);
  });

  $effect(() => {
    if (autofocus) input?.focus();
  });

  function add(list: Address[]) {
    const fresh = list.filter((a) => !taken.has(a.email.toLowerCase()));
    if (fresh.length) onchange([...value, ...fresh]);
  }
  /** Turns whatever is typed into pills; returns whether anything was added. */
  function commit(): boolean {
    const parsed = parseAddresses(text);
    if (!parsed.length) return false;
    add(parsed);
    text = '';
    return true;
  }
  function pick(i: number) {
    const o = options[i];
    if (!o) return;
    add([{ name: o.name, email: o.email }]);
    text = '';
    active = 0;
  }
  function remove(i: number) {
    onchange(value.filter((_, j) => j !== i));
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && options.length) {
      e.preventDefault();
      active = (active + 1) % options.length;
    } else if (e.key === 'ArrowUp' && options.length) {
      e.preventDefault();
      active = (active - 1 + options.length) % options.length;
    } else if (e.key === 'Enter' || e.key === ',' || e.key === ';') {
      if (options.length && e.key === 'Enter') {
        e.preventDefault();
        pick(active);
      } else if (text.trim() && commit()) e.preventDefault();
    } else if (e.key === 'Tab' && options.length && text.trim()) {
      e.preventDefault();
      pick(active);
    } else if (e.key === 'Backspace' && !text && value.length) {
      remove(value.length - 1);
    }
  }
  function onpaste(e: ClipboardEvent) {
    const t = e.clipboardData?.getData('text') ?? '';
    const parsed = parseAddresses(t);
    if (parsed.length && /[,;\n<]/.test(t)) {
      e.preventDefault();
      add(parsed);
    }
  }
  function onblur() {
    focused = false;
    commit();
  }
</script>

<div class="field-row">
  <span class="lbl" id="{listId}-l">{label}</span>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="box" onclick={() => input?.focus()}>
    {#each value as a, i (a.email)}
      <span class="pill" title={a.email}>
        {pillLabel(a)}
        <button
          type="button"
          class="x"
          tabindex="-1"
          aria-label="Remove {a.email}"
          onclick={(e) => {
            e.stopPropagation();
            remove(i);
          }}
        >
          <Icon name="x" size={12} />
        </button>
      </span>
    {/each}
    <input
      bind:this={input}
      bind:value={text}
      {onkeydown}
      {onpaste}
      onfocus={() => {
        focused = true;
        ensureContacts();
      }}
      {onblur}
      oninput={() => (active = 0)}
      role="combobox"
      aria-labelledby="{listId}-l"
      aria-expanded={options.length > 0}
      aria-controls={listId}
      aria-autocomplete="list"
      autocomplete="off"
      spellcheck="false"
    />
    {#if options.length}
      <ul class="pop" id={listId} role="listbox">
        {#each options as o, i (o.email)}
          <!-- mousedown keeps focus in the input so blur does not commit the half-typed text first -->
          <li
            role="option"
            aria-selected={i === active}
            class:on={i === active}
            onmousedown={(e) => {
              e.preventDefault();
              pick(i);
            }}
          >
            <b>{o.name ?? o.email}</b>
            {#if o.name}<span>{o.email}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .field-row {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--line);
  }
  .lbl {
    width: 28px;
    flex: none;
    font-size: 12px;
    color: var(--ink-muted);
  }
  .box {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    padding: 5px 0;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    max-width: 100%;
    padding: 1px 4px 1px 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-inset);
    font-size: 12px;
    line-height: 20px;
    animation: m-pop var(--dur-fast) var(--ease-spring);
  }
  .x {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    color: var(--ink-muted);
  }
  .x:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  input {
    flex: 1;
    min-width: 120px;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 13px;
    line-height: 22px;
    color: var(--ink);
  }
  .pop {
    position: absolute;
    z-index: 5;
    top: 100%;
    left: 0;
    min-width: 260px;
    margin: 2px 0 0;
    padding: var(--space-1);
    list-style: none;
    background: var(--bg-raised);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-pop);
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  li {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    padding: 5px var(--space-2);
    border-radius: var(--radius-sm);
    font-size: 13px;
    cursor: default;
  }
  li span {
    color: var(--ink-muted);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  li.on {
    background: var(--bg-selected);
  }
</style>
