<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import Button from '../../lib/components/Button.svelte';
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import { EXPIRY_DAYS, THRESHOLD_CHOICES_MB, expiryLabel } from '../../lib/compose/links';
  import { formatBytes } from '../../lib/format';
  import type { ShareList } from '../../lib/proto/ShareList';
  import { settings } from '../../lib/settings.svelte';

  let data = $state<ShareList | null>(null);
  let error = $state('');

  async function load() {
    try {
      data = await api.get<ShareList>('/shares');
      error = '';
    } catch {
      error = 'Could not load the shared files.';
    }
  }
  async function revoke(id: string) {
    try {
      await api.delete(`/shares/${encodeURIComponent(id)}`);
      await load();
    } catch {
      error = 'Could not revoke that link.';
    }
  }
  onMount(load);

  const live = (s: { revoked: boolean; expires_at: number }) =>
    !s.revoked && s.expires_at > Date.now();
  const when = (ms: number) => new Date(ms).toLocaleDateString(undefined, { dateStyle: 'medium' });
  const pct = $derived(
    data && data.cap ? Math.min(100, Math.round((data.used / data.cap) * 100)) : 0,
  );
</script>

<section>
  <h2 class="s-title">Shared files</h2>
  <p class="s-hint">
    Attachments that are too big for mail can go out as a link to the file on your server. Anyone
    with the link can download it until it expires or you revoke it. Links only work while your Mael
    server is running.
  </p>
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}

  <h3 class="s-label">When to offer a link</h3>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">Offer a link above</div>
        <div class="sub">Total size of the attachments in one message.</div>
      </div>
      <Dropdown
        label="Offer a link above"
        value={String(settings.value.shareThresholdMb)}
        options={THRESHOLD_CHOICES_MB.map((n) => ({ value: String(n), label: `${n} MB` }))}
        onchange={(v) => settings.set('shareThresholdMb', Number(v))}
      />
    </div>
    <div class="s-row">
      <div class="grow">
        <div class="name">Links expire after</div>
        <div class="sub">You can pick another time for each message.</div>
      </div>
      <Dropdown
        label="Links expire after"
        value={String(settings.value.shareExpiryDays)}
        options={EXPIRY_DAYS.map((d) => ({ value: String(d), label: expiryLabel(d) }))}
        onchange={(v) => settings.set('shareExpiryDays', Number(v))}
      />
    </div>
  </div>

  <h3 class="s-label">Links</h3>
  {#if data && !data.available}
    <p class="s-hint">
      Download links need <code>MAEL_PUBLIC_URL</code> to be set on the server (see the deploy guide).
    </p>
  {/if}
  {#if data}
    <p class="s-hint" aria-live="polite">
      Using {formatBytes(data.used)} of {formatBytes(data.cap)}. Largest file: {formatBytes(
        data.max_file,
      )}.
    </p>
    <div class="bar" role="img" aria-label="{pct}% of the storage for links is used">
      <div class="fill" style:width="{pct}%"></div>
    </div>
  {/if}
  <ul class="s-card">
    {#each data?.shares ?? [] as s (s.id)}
      <li class="s-row">
        <div class="grow">
          <div class="name">{s.filename}</div>
          <div class="sub">
            {formatBytes(s.size)} ·
            {#if s.revoked}revoked{:else if live(s)}expires {when(s.expires_at)}{:else}expired{/if}
            · {s.downloads}
            {s.downloads === 1 ? 'download' : 'downloads'}
          </div>
        </div>
        {#if live(s)}
          <Button size="sm" variant="danger" onclick={() => void revoke(s.id)}>Revoke</Button>
        {/if}
      </li>
    {:else}
      <li class="s-row"><span class="sub">{data ? 'No links yet.' : 'Loading…'}</span></li>
    {/each}
  </ul>
</section>

<style>
  .grow {
    flex: 1;
    min-width: 0;
  }
  .bar {
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-inset);
    margin-bottom: var(--space-3);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
  }
</style>
