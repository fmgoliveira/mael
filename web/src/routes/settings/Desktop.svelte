<script lang="ts">
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import { desktop } from '../../lib/platform/desktop.svelte';
  import { formatBytes } from '../../lib/format';

  const caps = [500, 1024, 2048, 5120, 10240].map((mb) => ({
    value: String(mb),
    label: mb >= 1024 ? `${mb / 1024} GB` : `${mb} MB`,
  }));

  $effect(() => {
    void desktop.refreshCacheSize();
  });
</script>

<section>
  <h2 class="s-title">Windows app</h2>
  <p class="s-hint">These apply to this computer only.</p>

  {#if desktop.prefs}
    {@const p = desktop.prefs}
    <div class="s-card">
      <div class="s-row">
        <label class="grow" for="d-tray">
          <div class="name">Keep running in the tray when closed</div>
          <div class="sub">Closing the window hides it and keeps new-mail alerts coming.</div>
        </label>
        <input
          id="d-tray"
          type="checkbox"
          checked={p.close_to_tray}
          onchange={(e) => void desktop.setPrefs({ close_to_tray: e.currentTarget.checked })}
        />
      </div>
      <div class="s-row">
        <label class="grow" for="d-auto">
          <div class="name">Start when I sign in to Windows</div>
          <div class="sub">Starts hidden in the tray.</div>
        </label>
        <input
          id="d-auto"
          type="checkbox"
          checked={p.autostart}
          onchange={(e) => void desktop.setPrefs({ autostart: e.currentTarget.checked })}
        />
      </div>
      <div class="s-row">
        <label class="grow" for="d-notify">
          <div class="name">New mail notifications</div>
          <div class="sub">
            For People and Invitations, with Done, Mark read and Reply buttons. Muted conversations
            and held senders never notify.
          </div>
        </label>
        <input
          id="d-notify"
          type="checkbox"
          checked={p.notifications}
          onchange={(e) => void desktop.setPrefs({ notifications: e.currentTarget.checked })}
        />
      </div>
    </div>

    <h3 class="s-label">Offline reading</h3>
    <div class="s-card">
      <div class="s-row">
        <div class="grow">
          <div class="name">Space for downloaded messages</div>
          <div class="sub">
            {formatBytes(desktop.cacheBytes)} used. The oldest messages are removed first when the limit
            is reached; they download again when opened.
          </div>
        </div>
        <Dropdown
          label="Space for downloaded messages"
          value={String(p.cache_cap_mb)}
          options={caps}
          onchange={(v) => void desktop.setPrefs({ cache_cap_mb: Number(v) })}
        />
      </div>
    </div>
  {/if}
</section>
