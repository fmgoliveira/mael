<script lang="ts">
  import { api, ApiException } from '../../lib/api';
  import { statusText } from '../../lib/accounts/presets';
  import Button from '../../lib/components/Button.svelte';
  import type { Account } from '../../lib/proto/Account';
  import { mail } from '../../lib/sync/mail.svelte';
  import { toasts } from '../../lib/toast.svelte';
  import AddAccount from './AddAccount.svelte';
  import { connectOAuth } from '../../lib/accounts/oauth';
  import { onMount } from 'svelte';

  let adding = $state(false);
  let removing = $state<string | null>(null);
  let confirming = $state<string | null>(null);
  let error = $state('');

  // The provider sends the browser back here with the result of the sign-in.
  onMount(() => {
    const q = new URLSearchParams(location.search);
    const bad = q.get('oauth_error');
    if (q.has('connected')) toasts.show('Account connected. Its mail is syncing.');
    if (bad)
      error =
        bad === 'denied'
          ? 'Sign-in was cancelled.'
          : bad === 'expired'
            ? 'The sign-in took too long. Try again.'
            : 'Sign-in failed. Try again, or check the setup guide.';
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
        <li class="s-row">
          <span class="dot" style:background="var(--account-{a.color})" aria-hidden="true"></span>
          <div class="meta">
            <input
              class="name"
              value={a.name}
              aria-label="Name of {a.email}"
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
            {#each [1, 2, 3, 4, 5, 6] as c (c)}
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
</style>
