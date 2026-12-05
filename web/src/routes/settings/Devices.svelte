<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiException } from '../../lib/api';
  import { auth } from '../../lib/auth/auth.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import type { Device } from '../../lib/proto/Device';

  let devices = $state<Device[]>([]);
  let loading = $state(true);
  let error = $state('');
  let revoking = $state<string | null>(null);

  async function load() {
    try {
      devices = await api.get<Device[]>('/auth/devices');
      error = '';
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not load devices.';
    } finally {
      loading = false;
    }
  }
  onMount(load);

  async function revoke(d: Device) {
    revoking = d.id;
    try {
      await api.delete(`/auth/devices/${encodeURIComponent(d.id)}`);
      if (d.current) {
        // The server dropped this session: leave at once instead of waiting for the next 401.
        auth.endLocally();
        return;
      }
      devices = devices.filter((x) => x.id !== d.id);
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not revoke the device.';
    } finally {
      revoking = null;
    }
  }

  const icon = (d: Device) =>
    d.platform === 'android' ? 'smartphone' : d.platform === 'windows' ? 'monitor' : 'globe';

  function seen(ts: number | null): string {
    if (ts === null) return 'Never used';
    const secs = Date.now() / 1000 - ts;
    if (secs < 90) return 'Active now';
    return `Last active ${new Date(ts * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}`;
  }
</script>

<section>
  <h2 class="t-title">Devices</h2>
  <p class="hint">
    Every browser and app signed in to your server. Revoking a device signs it out.
  </p>
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}
  {#if loading}
    <p class="hint">Loading…</p>
  {:else}
    <ul>
      {#each devices as d (d.id)}
        <li>
          <span class="glyph"><Icon name={icon(d)} size={20} /></span>
          <div class="meta">
            <div class="name">
              {d.name}
              {#if d.current}<span class="badge">This device</span>{/if}
            </div>
            <div class="sub">{seen(d.last_seen_at)}</div>
          </div>
          <Button variant="danger" size="sm" disabled={revoking === d.id} onclick={() => revoke(d)}>
            {d.current ? 'Sign out' : 'Revoke'}
          </Button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  h2 {
    margin: 0 0 var(--space-1);
  }
  .hint {
    margin: 0 0 var(--space-4);
    color: var(--ink-muted);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
  }
  li + li {
    border-top: 1px solid var(--line);
  }
  .glyph {
    color: var(--ink-subtle);
  }
  .meta {
    flex: 1;
    min-width: 0;
  }
  .name {
    font-weight: 500;
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .sub {
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
  }
  .badge {
    padding: 0 var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: 12px;
    line-height: 18px;
    font-weight: 500;
  }
</style>
