<script lang="ts">
  import { api, ApiException } from '../../lib/api';
  import {
    PRESETS,
    defaultPort,
    presetForEmail,
    statusText,
    type Preset,
  } from '../../lib/accounts/presets';
  import Button from '../../lib/components/Button.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { onMount } from 'svelte';
  import { connectOAuth } from '../../lib/accounts/oauth';
  import type { OAuthProviders } from '../../lib/proto/OAuthProviders';
  import type { Account } from '../../lib/proto/Account';
  import type { ConnectionSecurity } from '../../lib/proto/ConnectionSecurity';
  import type { CreateAccountRequest } from '../../lib/proto/CreateAccountRequest';
  import { mail } from '../../lib/sync/mail.svelte';

  let { ondone, oncancel }: { ondone: () => void; oncancel: () => void } = $props();

  const CUSTOM = PRESETS[3]!;
  let preset = $state<Preset>(CUSTOM);
  let email = $state('');
  /** What recipients see in From. */
  let name = $state('');
  /** Only you see this: sidebar and settings. */
  let label = $state('');
  let password = $state('');
  let imapHost = $state(CUSTOM.imapHost);
  let imapPort = $state(CUSTOM.imapPort);
  let imapSec = $state<ConnectionSecurity>(CUSTOM.imapSecurity);
  let smtpHost = $state(CUSTOM.smtpHost);
  let smtpPort = $state(CUSTOM.smtpPort);
  let smtpSec = $state<ConnectionSecurity>(CUSTOM.smtpSecurity);
  let username = $state('');
  let showServers = $state(false);
  let userPickedPreset = false;

  let busy = $state(false);
  let error = $state('');
  /** Set once the server accepted the account; from then on its live status is the "connection test". */
  let created = $state<Account | null>(null);

  const live = $derived(created ? (mail.account(created.id) ?? created) : null);
  const status = $derived(live ? statusText(live.status) : null);

  let oauth = $state<OAuthProviders>({ google: false, microsoft: false });
  onMount(async () => {
    try {
      oauth = await api.get<OAuthProviders>('/oauth/providers');
    } catch {
      /* IMAP still works */
    }
  });
  async function signIn(p: 'google' | 'microsoft') {
    busy = true;
    error = '';
    try {
      await connectOAuth(p, null);
    } catch (err) {
      error = err instanceof ApiException ? err.message : 'Could not start the sign-in.';
      busy = false;
    }
  }

  function choose(p: Preset, manual = true) {
    preset = p;
    if (manual) userPickedPreset = true;
    imapHost = p.imapHost;
    imapPort = p.imapPort;
    imapSec = p.imapSecurity;
    smtpHost = p.smtpHost;
    smtpPort = p.smtpPort;
    smtpSec = p.smtpSecurity;
    showServers = p.id === 'custom';
  }

  function onEmail() {
    if (!name || name === guessName(previousEmail)) name = guessName(email);
    previousEmail = email;
    const guess = presetForEmail(email);
    // Typing an iCloud address picks iCloud, unless the person already chose a provider themselves.
    if (guess && !userPickedPreset && guess.id !== preset.id) choose(guess, false);
  }
  let previousEmail = '';
  function guessName(addr: string): string {
    const local = addr.split('@')[0] ?? '';
    return local ? local[0]!.toUpperCase() + local.slice(1) : '';
  }

  const valid = $derived(
    /^\S+@\S+\.\S+$/.test(email) &&
      name.trim() !== '' &&
      password !== '' &&
      imapHost.trim() !== '' &&
      smtpHost.trim() !== '',
  );

  async function submit(e: Event) {
    e.preventDefault();
    if (!valid || busy) return;
    busy = true;
    error = '';
    const body: CreateAccountRequest = {
      provider: 'imap',
      name: label.trim() || email.trim(),
      sender_name: name.trim(),
      email: email.trim(),
      color: null,
      imap: {
        imap_host: imapHost.trim(),
        imap_port: imapPort,
        imap_security: imapSec,
        smtp_host: smtpHost.trim(),
        smtp_port: smtpPort,
        smtp_security: smtpSec,
        username: (username || email).trim(),
        password,
      },
    };
    try {
      const a = await api.post<Account>('/accounts', body);
      mail.applyAccount(a);
      created = a;
    } catch (err) {
      error = err instanceof ApiException ? err.message : 'Could not reach your Mael server.';
      showServers ||= /host|port|imap|smtp|localhost/i.test(error);
    } finally {
      busy = false;
    }
  }

  /** A rejected account is removed so the person can try again with the right password. */
  async function retry() {
    if (!created) return;
    busy = true;
    try {
      await api.delete(`/accounts/${encodeURIComponent(created.id)}`);
      mail.dropAccount(created.id);
    } catch {
      /* it will be listed under Accounts for manual removal */
    }
    created = null;
    password = '';
    busy = false;
  }
</script>

<div class="card">
  {#if created && live && status}
    <div class="result" class:bad={status.tone === 'bad'} aria-live="polite">
      <span class="glyph">
        {#if status.tone === 'ok'}<Icon name="check-circle" size={22} />
        {:else if status.tone === 'busy'}<span class="spin" aria-hidden="true"></span>
        {:else}<Icon name="alert" size={22} />{/if}
      </span>
      <div>
        <h3>{live.email}</h3>
        <p role={status.tone === 'bad' ? 'alert' : undefined}>{status.text}</p>
      </div>
    </div>
    <div class="actions">
      {#if status.tone === 'bad'}
        <Button onclick={retry} disabled={busy}>Remove and try again</Button>
        <Button variant="ghost" onclick={ondone}>Keep it anyway</Button>
      {:else}
        <Button variant="primary" onclick={ondone}>
          {status.tone === 'ok' ? 'Done' : 'Continue in background'}
        </Button>
      {/if}
    </div>
  {:else}
    {#if oauth.google || oauth.microsoft}
      <div class="sso">
        {#if oauth.google}
          <Button onclick={() => signIn('google')} disabled={busy}>Sign in with Google</Button>
        {/if}
        {#if oauth.microsoft}
          <Button onclick={() => signIn('microsoft')} disabled={busy}>
            Sign in with Microsoft
          </Button>
        {/if}
      </div>
      <p class="or">or add any account with IMAP</p>
    {/if}
    <form onsubmit={submit} novalidate>
      <div class="chips" role="radiogroup" aria-label="Provider">
        {#each PRESETS as p (p.id)}
          <button
            type="button"
            role="radio"
            aria-checked={preset.id === p.id}
            class:on={preset.id === p.id}
            onclick={() => choose(p)}
          >
            {p.label}
          </button>
        {/each}
      </div>
      <label class="field">
        <span>Email address</span><input
          type="email"
          bind:value={email}
          oninput={onEmail}
          autocomplete="off"
          required
        />
      </label>
      <label class="field">
        <span>Your name <small>(shown on sent mail)</small></span><input
          bind:value={name}
          autocomplete="off"
          required
        />
      </label>
      <label class="field">
        <span>Label <small>(only you see it, optional)</small></span><input
          bind:value={label}
          placeholder="Work, Personal, Newsletters…"
          autocomplete="off"
        />
      </label>
      <label class="field">
        <span>Password</span><input
          type="password"
          bind:value={password}
          autocomplete="off"
          required
        />
        <small>{preset.note}</small>
      </label>
      <button
        type="button"
        class="link"
        aria-expanded={showServers}
        onclick={() => (showServers = !showServers)}
      >
        <Icon name={showServers ? 'chevron-down' : 'chevron-right'} size={14} />Server settings
      </button>
      {#if showServers}
        <fieldset class="servers">
          <label class="field wide">
            <span>Login name</span><input
              bind:value={username}
              placeholder={email || 'Same as the address'}
              autocomplete="off"
            />
          </label>
          <label class="field wide">
            <span>IMAP server</span><input bind:value={imapHost} placeholder="imap.example.com" />
          </label>
          <label class="field">
            <span>Port</span><input type="number" bind:value={imapPort} min="1" max="65535" />
          </label>
          <label class="field">
            <span>Security</span>
            <select bind:value={imapSec} onchange={() => (imapPort = defaultPort('imap', imapSec))}>
              <option value="tls">SSL/TLS</option><option value="starttls">STARTTLS</option>
            </select>
          </label>
          <label class="field wide">
            <span>SMTP server</span><input bind:value={smtpHost} placeholder="smtp.example.com" />
          </label>
          <label class="field">
            <span>Port</span><input type="number" bind:value={smtpPort} min="1" max="65535" />
          </label>
          <label class="field">
            <span>Security</span>
            <select bind:value={smtpSec} onchange={() => (smtpPort = defaultPort('smtp', smtpSec))}>
              <option value="tls">SSL/TLS</option><option value="starttls">STARTTLS</option>
            </select>
          </label>
        </fieldset>
      {/if}
      {#if error}<p class="field-error" role="alert">{error}</p>{/if}
      <div class="actions">
        <Button variant="primary" type="submit" disabled={!valid || busy}>
          {busy ? 'Connecting…' : 'Connect account'}
        </Button>
        <Button variant="ghost" onclick={oncancel}>Cancel</Button>
      </div>
    </form>
  {/if}
</div>

<style>
  .card {
    padding: var(--space-6);
    margin-bottom: var(--space-4);
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--ink) 3.5%, transparent);
    box-shadow: 0 0 0 1px var(--line);
    animation: m-rise var(--dur-base) var(--ease-out);
  }
  form {
    display: grid;
    gap: var(--space-4);
    max-width: 520px;
  }
  small {
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
  }
  .chips {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius-md);
    background: var(--hover-fill);
    width: fit-content;
  }
  .chips button {
    height: 28px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-muted);
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .chips button.on {
    background: var(--active-fill);
    color: var(--ink);
    box-shadow: var(--shadow-sm);
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    width: fit-content;
    font-size: 13px;
    color: var(--accent-ink);
  }
  .servers {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    border: 0;
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .wide {
    grid-column: 1 / -1;
  }
  .actions {
    display: flex;
    gap: var(--space-2);
  }
  .result {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    margin-bottom: var(--space-4);
    color: var(--done);
  }
  .result.bad {
    color: var(--danger);
  }
  .result h3 {
    margin: 0;
    font-size: 14px;
    color: var(--ink);
  }
  .result p {
    margin: 2px 0 0;
    font-size: 13px;
    color: var(--ink-muted);
  }
  .glyph {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
  }
  .spin {
    width: 18px;
    height: 18px;
    border: 2px solid var(--line-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .sso {
    display: flex;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
  }
  .or {
    margin: var(--space-3) 0;
    color: var(--ink-muted);
    font-size: 12px;
  }
</style>
