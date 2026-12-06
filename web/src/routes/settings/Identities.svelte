<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiException } from '../../lib/api';
  import Button from '../../lib/components/Button.svelte';
  import { library } from '../../lib/library/library.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import type { Identity } from '../../lib/proto/Identity';
  import type { IdentityPatch } from '../../lib/proto/IdentityPatch';

  let list = $state<Identity[]>([]);
  let error = $state('');
  let adding = $state<{ accountId: string; name: string; email: string } | null>(null);

  async function load() {
    try {
      list = await api.get<Identity[]>('/identities');
    } catch {
      error = 'Could not load addresses.';
    }
  }
  onMount(load);

  const accountName = (id: string) => mail.accounts.find((a) => a.id === id)?.name ?? id;

  async function patch(i: Identity, p: Partial<IdentityPatch>) {
    try {
      await api.patch(`/identities/${encodeURIComponent(i.id)}`, {
        name: null,
        is_default: null,
        signature_new: null,
        signature_reply: null,
        hidden: null,
        ...p,
      });
      await load();
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not save.';
    }
  }
  async function remove(i: Identity) {
    try {
      await api.delete(`/identities/${encodeURIComponent(i.id)}`);
      await load();
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not remove the address.';
    }
  }
  async function add() {
    if (!adding) return;
    try {
      await api.post(`/accounts/${encodeURIComponent(adding.accountId)}/identities`, {
        name: adding.name.trim(),
        email: adding.email.trim(),
      });
      adding = null;
      error = '';
      await load();
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not add the address.';
    }
  }
</script>

<section>
  <h2 class="s-title">Addresses</h2>
  <p class="s-hint">
    The addresses you can send from, and the name recipients see for each. Aliases found at Gmail or
    Outlook appear here by themselves. Pick a signature for new messages and one for replies.
  </p>
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}

  <ul class="s-card">
    {#each list as i (i.id)}
      <li class="s-row item">
        <div class="head">
          <div class="who">
            <input
              class="nm"
              value={i.name}
              placeholder="Name on sent mail"
              aria-label="Name shown on mail sent from {i.email}"
              onblur={(e) => {
                const v = e.currentTarget.value.trim();
                if (v !== i.name) void patch(i, { name: v });
              }}
              onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
            />
            <div class="line">
              <span class="sub">{i.email}</span>
              <span class="sub">{accountName(i.account_id)}</span>
            </div>
          </div>
          {#if i.is_default}
            <span class="badge">Default</span>
          {:else}
            <Button size="sm" variant="ghost" onclick={() => patch(i, { is_default: true })}>
              Make default
            </Button>
          {/if}
          {#if !i.is_default}
            <label class="show" title="Leave this address out of the From list when writing">
              <input
                type="checkbox"
                checked={!i.hidden}
                onchange={(e) => patch(i, { hidden: !e.currentTarget.checked })}
              />
              In From list
            </label>
          {/if}
          {#if i.kind === 'manual'}
            <Button size="sm" variant="danger" onclick={() => remove(i)}>Remove</Button>
          {/if}
        </div>
        <div class="sigs">
          <label>
            New messages
            <select
              class="input"
              value={i.signature_new ?? ''}
              onchange={(e) => patch(i, { signature_new: e.currentTarget.value })}
            >
              <option value="">None</option>
              {#each library.signatures as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
            </select>
          </label>
          <label>
            Replies
            <select
              class="input"
              value={i.signature_reply ?? ''}
              onchange={(e) => patch(i, { signature_reply: e.currentTarget.value })}
            >
              <option value="">None</option>
              {#each library.signatures as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
            </select>
          </label>
        </div>
      </li>
    {/each}
  </ul>

  {#if adding}
    <div class="s-card form">
      <label class="lbl" for="al-acc">Account</label>
      <select id="al-acc" class="input" bind:value={adding.accountId}>
        {#each mail.accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
      </select>
      <label class="lbl" for="al-email">Address</label>
      <input id="al-email" class="input" type="email" bind:value={adding.email} />
      <label class="lbl" for="al-name">Name shown</label>
      <input id="al-name" class="input" bind:value={adding.name} />
      <p class="s-hint">
        The provider has to allow sending as this address. IMAP accounts send it through the
        account's own SMTP server.
      </p>
      <div class="actions">
        <Button variant="ghost" onclick={() => (adding = null)}>Cancel</Button>
        <Button variant="primary" disabled={!adding.email.includes('@')} onclick={add}>Add</Button>
      </div>
    </div>
  {:else if mail.accounts.length}
    <div class="actions">
      <Button
        variant="primary"
        onclick={() => (adding = { accountId: mail.accounts[0]!.id, name: '', email: '' })}
      >
        Add an alias
      </Button>
    </div>
  {/if}
</section>

<style>
  .show {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    font-size: 12px;
    color: var(--ink-subtle);
    white-space: nowrap;
  }
  .item {
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-2);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-2);
  }
  .nm {
    min-width: 0;
    width: 260px;
    max-width: 100%;
    /* The padding and border are pulled back out so the text lines up with the rows below. */
    margin-left: calc(-1 * (var(--space-2) + 1px));
    padding: 2px var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background: none;
    color: var(--ink);
    font: inherit;
    font-weight: 600;
  }
  .nm:hover,
  .nm:focus-visible {
    background: var(--hover-fill);
  }
  .sub,
  .lbl {
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .sigs {
    display: flex;
    gap: var(--space-3);
  }
  .sigs label {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--ink-muted);
  }
  .badge {
    padding: 0 var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: 12px;
    line-height: 18px;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4);
    margin-top: var(--space-3);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
  @media (max-width: 719px) {
    .head {
      flex-wrap: wrap;
    }
    .who {
      flex: 1 1 100%;
    }
    .nm {
      width: calc(100% + var(--space-2) + 1px);
    }
  }
</style>
