<script lang="ts">
  import { tick } from 'svelte';
  import * as actions from '../actions';
  import { fuzzyFilter } from '../fuzzy';
  import { labelNameProblem } from '../store/model';
  import { mail } from '../sync/mail.svelte';
  import { ui } from '../ui.svelte';
  import Icon from './Icon.svelte';

  /** Move-to-folder and label pickers: type to filter, arrows to choose, Enter to apply, Esc to close. */
  let query = $state('');
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();

  const picker = $derived(ui.picker);
  const ids = $derived(picker?.ids ?? []);
  const threads = $derived(ids.map((id) => mail.thread(id)).filter((t) => !!t));

  type Row = {
    id: string;
    name: string;
    account: string;
    checked: boolean;
    indeterminate: boolean;
  };

  const rows = $derived.by(() => {
    if (!picker) return [] as Row[];
    const accountIds = [...new Set(threads.map((t) => t!.account_id))];
    const multi = mail.accounts.length > 1;
    const candidates = mail.mailboxes.filter(
      (m) =>
        accountIds.includes(m.account_id) &&
        (picker.kind === 'move'
          ? m.role !== 'snoozed' && m.role !== 'drafts'
          : m.role === 'custom'),
    );
    const all: Row[] = candidates.map((m) => {
      const have = threads.filter((t) => t!.labels.includes(m.id)).length;
      return {
        id: m.id,
        name: m.name,
        account: multi ? (mail.account(m.account_id)?.name ?? '') : '',
        checked: have === threads.length && have > 0,
        indeterminate: have > 0 && have < threads.length,
      };
    });
    return fuzzyFilter(query, all, (r) => `${r.name} ${r.account}`);
  });

  /** The one account a new label can go to: the threads' account when they share one. */
  const createAccount = $derived.by(() => {
    const ids = [...new Set(threads.map((t) => t!.account_id))];
    return ids.length === 1 ? ids[0]! : null;
  });
  /** "Create label" is offered for a typed name that is not already one of the labels shown. */
  const createName = $derived(query.trim());
  const offerCreate = $derived(
    picker?.kind === 'label' &&
      createName !== '' &&
      !rows.some((r) => r.name.toLowerCase() === createName.toLowerCase()),
  );
  const options = $derived(rows.length + (offerCreate ? 1 : 0));
  let problem = $state<string | null>(null);

  async function create() {
    if (!picker || !createAccount) return;
    problem = labelNameProblem(createName, createAccount, mail.mailboxes);
    if (problem) return;
    // The picker stays open: the new label shows up ticked.
    await actions.createLabel(ids, createAccount, createName);
  }

  $effect(() => {
    void query;
    problem = null;
  });

  $effect(() => {
    if (picker) {
      query = '';
      active = 0;
      void tick().then(() => input?.focus());
    }
  });
  $effect(() => {
    void query;
    active = 0;
  });

  function close() {
    ui.picker = null;
  }

  /**
   * A tap outside closes at once (on touch, the click after a tap was not reliable while the
   * on-screen keyboard was closing). The click that still follows is swallowed so it cannot land
   * on whatever lies under the scrim.
   */
  function dismiss(e: PointerEvent) {
    e.preventDefault();
    close();
    const swallow = (ev: Event) => {
      ev.stopPropagation();
      ev.preventDefault();
    };
    window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, true), 500);
  }

  async function choose(row: Row | undefined) {
    if (!row || !picker) return;
    const target = ids;
    const kind = picker.kind; // read before close(): it clears the picker
    close();
    if (kind === 'move') await actions.move(target, row.id);
    else await actions.label(target, row.checked ? [] : [row.id], row.checked ? [row.id] : []);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') active = Math.min(options - 1, active + 1);
    else if (e.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (e.key === 'Enter')
      void (active === rows.length && offerCreate ? create() : choose(rows[active]));
    else if (e.key === 'Escape') close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#if picker}
  <button class="scrim" aria-label="Close" onpointerdown={dismiss} onclick={close}></button>
  <div class="panel" role="dialog" aria-label={picker.kind === 'move' ? 'Move to' : 'Label as'}>
    <div class="field-row">
      <Icon name={picker.kind === 'move' ? 'folder' : 'tag'} size={16} />
      <input
        bind:this={input}
        bind:value={query}
        {onkeydown}
        placeholder={picker.kind === 'move' ? 'Move to…' : 'Label as…'}
        aria-label="Filter"
        role="combobox"
        aria-expanded="true"
        aria-controls="picker-list"
        aria-activedescendant={rows[active]
          ? `pk-${rows[active]!.id}`
          : offerCreate && active === rows.length
            ? 'pk-create'
            : undefined}
      />
    </div>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <ul id="picker-list" role="listbox">
      {#each rows as r, i (r.id)}
        <li id="pk-{r.id}" role="option" aria-selected={i === active}>
          <button
            class:active={i === active}
            onmousemove={() => (active = i)}
            onclick={() => choose(r)}
          >
            <span class="tick">
              {#if r.checked}<Icon name="check" size={14} />{:else if r.indeterminate}<Icon
                  name="minus"
                  size={14}
                />{/if}
            </span>
            <span class="name">{r.name}</span>
            {#if r.account}<span class="acct">{r.account}</span>{/if}
          </button>
        </li>
      {:else}
        {#if !offerCreate}
          <li class="none">
            {picker.kind === 'label' ? 'No labels match.' : 'No folders match.'}
          </li>
        {/if}
      {/each}
      {#if offerCreate}
        <li id="pk-create" role="option" aria-selected={active === rows.length}>
          <button
            class:active={active === rows.length}
            disabled={!createAccount}
            onmousemove={() => (active = rows.length)}
            onclick={create}
          >
            <span class="tick"><Icon name="plus" size={14} /></span>
            <span class="name">Create label “{createName}”</span>
          </button>
        </li>
        {#if !createAccount}
          <li class="none">
            These conversations are in different accounts. Pick conversations from one account to
            create a label.
          </li>
        {/if}
      {/if}
    </ul>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    /* A button does not stretch to its insets; without a size only a strip at the top caught taps. */
    width: 100%;
    height: 100%;
    border: 0;
    padding: 0;
    background: var(--scrim);
    z-index: 70;
    touch-action: manipulation;
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  .panel {
    position: fixed;
    z-index: 71;
    top: 18vh;
    left: 50%;
    translate: -50% 0;
    width: min(420px, calc(100vw - var(--space-8)));
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    animation: m-pop var(--dur-fast) var(--ease-out);
  }
  .field-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-4);
    height: 48px;
    border-bottom: 1px solid var(--line);
    color: var(--ink-subtle);
  }
  input {
    flex: 1;
    border: 0;
    background: transparent;
    height: 100%;
    font-size: 15px;
  }
  input:focus-visible {
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--space-1);
    max-height: 320px;
    overflow-y: auto;
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 32px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: left;
  }
  button.active {
    background: var(--bg-hover);
  }
  .tick {
    width: 16px;
    color: var(--accent);
    display: inline-grid;
    place-items: center;
  }
  .name {
    flex: 1;
  }
  .acct,
  .none {
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .none {
    padding: var(--space-3);
    text-align: center;
  }
  .problem {
    margin: 0;
    padding: var(--space-2) var(--space-4) 0;
    color: var(--danger);
    font-size: 12px;
  }
  button:disabled {
    color: var(--ink-subtle);
  }
</style>
