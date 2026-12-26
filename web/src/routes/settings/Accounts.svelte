<script lang="ts">
  import { api, ApiException } from '../../lib/api';
  import { statusText } from '../../lib/accounts/presets';
  import Button from '../../lib/components/Button.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import type { Account } from '../../lib/proto/Account';
  import { mail } from '../../lib/sync/mail.svelte';
  import { calendar } from '../../lib/calendar/calendar.svelte';
  import { toasts } from '../../lib/toast.svelte';
  import AddAccount from './AddAccount.svelte';
  import { connectOAuth, oauthMessage } from '../../lib/accounts/oauth';
  import { onMount } from 'svelte';

  let adding = $state(false);
  let removing = $state<string | null>(null);
  let confirming = $state<string | null>(null);
  let error = $state('');

  // The provider sends the browser back here with the result of the sign-in.
  onMount(() => {
    void calendar.refresh();
    const q = new URLSearchParams(location.search);
    const bad = q.get('oauth_error');
    if (q.has('connected')) toasts.show('Account connected. Its mail is syncing.');
    if (bad) error = oauthMessage(bad, q.get('detail'));
    if (q.has('connected') || bad) history.replaceState(null, '', location.pathname);
  });

  async function reconnect(a: Account) {
    try {
      await connectOAuth(a.provider === 'gmail' ? 'google' : 'microsoft', a.id);
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not start the sign-in.';
    }
  }

  async function patch(a: Account, change: { name?: string; color?: number }) {
    const before = a;
    // The colour dots everywhere follow at once; a failed save puts the old value back.
    mail.applyAccount({ ...a, ...change });
    try {
      const saved = await api.patch<Account>(`/accounts/${encodeURIComponent(a.id)}`, change);
      mail.applyAccount(saved);
      error = '';
    } catch (e) {
      mail.applyAccount(before);
      error = e instanceof ApiException ? e.message : 'Could not save the change.';
    }
  }

  /** Saves a new order; the list follows at once and goes back if the server refuses. */
  async function reorder(ids: string[]) {
    const before = mail.accounts;
    mail.applyOrder(ids);
    try {
      const saved = await api.put<Account[]>('/accounts/order', { ids });
      for (const acc of saved) mail.applyAccount(acc);
      error = '';
    } catch (e) {
      for (const acc of before) mail.applyAccount(acc);
      error = e instanceof ApiException ? e.message : 'Could not save the order.';
    }
  }

  /** The row picked up by its handle, and the row it hovers over. */
  let dragging = $state<string | null>(null);
  let over = $state<string | null>(null);
  /** Only the handle starts a drag, so the label field keeps its normal text selection. */
  let armed = $state<string | null>(null);

  function drop(target: string) {
    const from = dragging;
    dragging = over = armed = null;
    if (!from || from === target) return;
    const ids = mail.accounts.map((x) => x.id);
    ids.splice(ids.indexOf(from), 1);
    ids.splice(ids.indexOf(target), 0, from);
    void reorder(ids);
  }

  /** Keyboard: the handle moves its row with the arrow keys. */
  function nudge(a: Account, e: KeyboardEvent) {
    const by = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0;
    if (!by) return;
    e.preventDefault();
    const ids = mail.accounts.map((x) => x.id);
    const i = ids.indexOf(a.id);
    const j = i + by;
    if (j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j]!, ids[i]!];
    void reorder(ids);
  }

  function rename(a: Account, e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const v = input.value.trim();
    if (!v) input.value = a.name;
    else if (v !== a.name) void patch(a, { name: v });
  }

  async function remove(a: Account) {
    removing = a.id;
    try {
      await api.delete(`/accounts/${encodeURIComponent(a.id)}`);
      mail.dropAccount(a.id);
      confirming = null;
      toasts.show(`${a.email} removed. Its mail stays in your mailbox provider.`);
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not remove the account.';
    } finally {
      removing = null;
    }
  }
</script>

<section>
  <header>
    <div>
      <h2 class="s-title">Accounts</h2>
      <p class="hint">Mail accounts synced by your Mael server.</p>
    </div>
    {#if !adding}<Button variant="primary" onclick={() => (adding = true)}>Add account</Button>{/if}
  </header>

  {#if error}<p class="field-error" role="alert">{error}</p>{/if}

  {#if adding}
    <AddAccount ondone={() => (adding = false)} oncancel={() => (adding = false)} />
  {/if}

  {#if mail.accounts.length}
    <ul class="s-card">
      {#each mail.accounts as a (a.id)}
        {@const st = statusText(a.status)}
        <li
          class="s-row"
          class:dragging={dragging === a.id}
          class:over={over === a.id && dragging !== a.id}
          draggable={armed === a.id}
          ondragstart={(e) => {
            dragging = a.id;
            e.dataTransfer?.setData('text/plain', a.id);
            if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
          }}
          ondragover={(e) => {
            if (!dragging) return;
            e.preventDefault();
            over = a.id;
          }}
          ondrop={(e) => {
            e.preventDefault();
            drop(a.id);
          }}
          ondragend={() => (dragging = over = armed = null)}
        >
          <button
            type="button"
            class="grip"
            aria-label="Reorder {a.name}: drag, or use the arrow keys"
            onpointerdown={() => (armed = a.id)}
            onpointerup={() => (armed = null)}
            onkeydown={(e) => nudge(a, e)}
          >
            <Icon name="grip" size={16} />
          </button>
          <span class="dot" style:background="var(--account-{a.color})" aria-hidden="true"></span>
          <div class="meta">
            <input
              class="name"
              value={a.name}
              aria-label="Label of {a.email}"
              title="Label: only you see it. Sent mail uses the name under Addresses."
              onblur={(e) => rename(a, e)}
              onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
            />
            <div class="sub">
              {a.email}
              <span class="st" class:bad={st.tone === 'bad'} class:ok={st.tone === 'ok'}>
                {st.tone === 'busy'
                  ? 'Syncing…'
                  : st.tone === 'ok'
                    ? 'Connected'
                    : a.status === 'auth_error'
                      ? 'Sign-in failed'
                      : 'Offline'}
              </span>
            </div>
            {#if st.tone === 'bad'}<p class="why" role="status">
                {a.status_detail ?? st.text}
              </p>{/if}
          </div>
          <div class="colors" role="radiogroup" aria-label="Colour of {a.email}">
            {#each Array.from({ length: 12 }, (_, i) => i + 1) as c (c)}
              <button
                type="button"
                role="radio"
                aria-checked={a.color === c}
                aria-label="Colour {c}"
                class:on={a.color === c}
                style:background="var(--account-{c})"
                onclick={() => a.color !== c && patch(a, { color: c })}
              ></button>
            {/each}
          </div>
          {#if a.status === 'auth_error' && (a.provider === 'gmail' || a.provider === 'graph')}
            <Button size="sm" onclick={() => reconnect(a)}>Reconnect</Button>
          {:else if calendar.stateOf(a.id) === 'needs_reconnect' && (a.provider === 'gmail' || a.provider === 'graph')}
            <Button size="sm" onclick={() => reconnect(a)}>Reconnect to enable calendar</Button>
          {/if}
          {#if confirming === a.id}
            <Button
              variant="danger"
              size="sm"
              disabled={removing === a.id}
              onclick={() => remove(a)}
            >
              Remove for sure
            </Button>
            <Button variant="ghost" size="sm" onclick={() => (confirming = null)}>Keep</Button>
          {:else}
            <Button variant="danger" size="sm" onclick={() => (confirming = a.id)}>Remove</Button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if !adding}
    <p class="hint">No accounts yet. Add one to start syncing mail.</p>
  {/if}
</section>

<style>
  .grip {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-subtle);
    cursor: grab;
  }
  .grip:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .grip:focus-visible {
    outline: 2px solid var(--accent);
  }
  .s-row.dragging {
    opacity: 0.45;
  }
  .s-row.over {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-2);
  }
  .hint {
    margin: 0;
    color: var(--ink-muted);
  }
  ul {
    list-style: none;
    margin: var(--space-4) 0 0;
    padding: 0;
  }
  li {
    gap: var(--space-4);
  }
  .dot {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    transition: background-color var(--dur-base) var(--ease-out);
  }
  .meta {
    flex: 1;
    min-width: 0;
  }
  .name {
    width: 100%;
    height: 26px;
    padding: 0 var(--space-1);
    margin-left: calc(var(--space-1) * -1);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    font-weight: 500;
    color: var(--ink);
  }
  .name:hover {
    background: var(--hover-fill);
  }
  .name:focus-visible {
    outline: none;
    border-color: var(--accent);
    background: var(--bg);
  }
  .sub {
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  .st.ok {
    color: var(--done);
  }
  .st.bad {
    color: var(--danger);
  }
  .why {
    overflow-wrap: anywhere;
    margin: var(--space-1) 0 0;
    font-size: 12px;
    color: var(--danger);
  }
  .colors {
    display: flex;
    gap: 6px;
  }
  .colors button {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    transition:
      transform var(--dur-fast) var(--ease-spring),
      box-shadow var(--dur-fast) var(--ease-out);
  }
  .colors button:hover {
    transform: scale(1.2);
  }
  .colors button.on {
    box-shadow:
      0 0 0 2px var(--bg),
      0 0 0 4px var(--ink-muted);
  }
  @media (max-width: 719px) {
    /* Grip, dot, name and the buttons share the first line; the colours get a line of their own. */
    .s-row {
      flex-wrap: wrap;
      gap: var(--space-3);
      padding: var(--space-3) var(--space-4);
    }
    .colors {
      order: 10;
      flex: 1 1 100%;
      flex-wrap: wrap;
      gap: var(--space-3);
    }
    .colors button {
      width: 22px;
      height: 22px;
    }
  }
</style>
