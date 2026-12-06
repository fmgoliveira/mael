<script lang="ts">
  import { tick } from 'svelte';
  import Button from '../../lib/components/Button.svelte';
  import Brand from '../../lib/components/Brand.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { auth } from '../../lib/auth/auth.svelte';
  import { loginErrorMessage } from '../../lib/auth/messages';
  import {
    checkServer,
    forgetServer,
    isDesktop,
    needsServer,
    normalizeServerUrl,
    saveServer,
    serverBase,
  } from '../../lib/platform';

  let { onsuccess }: { onsuccess: () => void } = $props();

  let step = $state<'server' | 'password' | 'code'>(needsServer() ? 'server' : 'password');
  let server = $state(serverBase());
  const desktop = isDesktop();
  let email = $state('');
  let password = $state('');
  let code = $state('');
  let error = $state('');
  let busy = $state(false);
  let codeInput: HTMLInputElement | undefined = $state();

  async function useServer(e: SubmitEvent) {
    e.preventDefault();
    const url = normalizeServerUrl(server);
    if (!url) {
      error = 'That does not look like a server address. Try https://mail.example.com.';
      return;
    }
    busy = true;
    error = '';
    const ok = await checkServer(url);
    busy = false;
    if (!ok) {
      error = 'No Mael server answered at that address. Check it and your connection.';
      return;
    }
    saveServer(url);
    server = url;
    step = 'password';
    await tick();
  }

  function changeServer() {
    forgetServer();
    error = '';
    step = 'server';
  }

  async function next(e: SubmitEvent) {
    e.preventDefault();
    if (!email.trim() || !password) return;
    error = '';
    step = 'code';
    await tick();
    codeInput?.focus();
  }

  async function submit(e?: SubmitEvent) {
    e?.preventDefault();
    if (busy || code.replace(/\s/g, '').length < 6) return;
    busy = true;
    error = '';
    try {
      await auth.login(email, password, code);
      onsuccess();
    } catch (err) {
      error = loginErrorMessage(err);
      code = '';
      await tick();
      codeInput?.focus();
    } finally {
      busy = false;
    }
  }

  function oninput() {
    code = code.replace(/[^\d]/g, '').slice(0, 6);
    if (code.length === 6) void submit();
  }
</script>

<div class="screen">
  <div class="card">
    <h1 class="brand" aria-label="Mael"><Brand height={40} /></h1>
    {#if step === 'server'}
      <p class="lead">Where is your Mael server?</p>
      <form onsubmit={useServer}>
        <label class="field">
          <span>Server address</span>
          <input
            type="text"
            inputmode="url"
            autocomplete="url"
            placeholder="mail.example.com"
            required
            bind:value={server}
          />
        </label>
        {#if error}<p class="field-error" role="alert">{error}</p>{/if}
        <Button variant="primary" type="submit" class="wide" disabled={busy}>
          {busy ? 'Checking…' : 'Continue'}
        </Button>
      </form>
    {:else if step === 'password'}
      <p class="lead">Sign in to your mail.</p>
      <form onsubmit={next}>
        <label class="field">
          <span>Email</span>
          <input type="email" autocomplete="username" required bind:value={email} />
        </label>
        <label class="field">
          <span>Password</span>
          <input type="password" autocomplete="current-password" required bind:value={password} />
        </label>
        {#if error}<p class="field-error" role="alert">{error}</p>{/if}
        <Button variant="primary" type="submit" class="wide">Continue</Button>
        {#if desktop}
          <Button variant="ghost" class="wide" onclick={changeServer}>
            Change server ({server.replace(/^https?:\/\//, '')})
          </Button>
        {/if}
      </form>
    {:else}
      <p class="lead">Enter the 6-digit code from your authenticator app.</p>
      <form onsubmit={submit}>
        <label class="field">
          <span>Authenticator code</span>
          <input
            class="code"
            inputmode="numeric"
            autocomplete="one-time-code"
            maxlength="6"
            placeholder="000000"
            bind:this={codeInput}
            bind:value={code}
            {oninput}
          />
        </label>
        {#if error}<p class="field-error" role="alert">{error}</p>{/if}
        <Button variant="primary" type="submit" class="wide" disabled={busy || code.length < 6}>
          {busy ? 'Signing in…' : 'Sign in'}
        </Button>
        <Button
          variant="ghost"
          class="wide"
          onclick={() => {
            step = 'password';
            error = '';
            code = '';
          }}
        >
          <Icon name="chevron-left" /> Back
        </Button>
      </form>
    {/if}
  </div>
</div>

<style>
  .screen {
    min-height: 100%;
    display: grid;
    place-items: center;
    padding: var(--space-6);
    background: var(--bg-sidebar);
  }
  .card {
    width: min(380px, 100%);
    padding: var(--space-8);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-rise var(--dur-slow) var(--ease-out);
  }
  .brand {
    margin: 0 0 var(--space-1);
    line-height: 0;
  }
  .lead {
    margin: 0 0 var(--space-6);
    color: var(--ink-muted);
  }
  form {
    display: grid;
    gap: var(--space-4);
  }
  .code {
    font-size: 22px;
    letter-spacing: 0.4em;
    text-align: center;
    height: 48px;
    font-variant-numeric: tabular-nums;
  }
  :global(.wide) {
    width: 100%;
  }
</style>
