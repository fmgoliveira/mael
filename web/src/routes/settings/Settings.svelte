<script lang="ts">
  import { router } from '../../lib/router.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import type { IconName } from '../../lib/components/icons';
  import Accounts from './Accounts.svelte';
  import Appearance from './Appearance.svelte';
  import Devices from './Devices.svelte';
  import Cleanup from './Cleanup.svelte';
  import Productivity from './Productivity.svelte';
  import Notifications from './Notifications.svelte';
  import Rules from './Rules.svelte';
  import Identities from './Identities.svelte';
  import Signatures from './Signatures.svelte';
  import Templates from './Templates.svelte';
  import SharedFiles from './SharedFiles.svelte';
  import Desktop from './Desktop.svelte';
  import Health from './Health.svelte';
  import Calendar from './Calendar.svelte';
  import { health } from '../../lib/health.svelte';
  import { isDesktop } from '../../lib/platform';

  let { section }: { section: string } = $props();

  const sections: { id: string; label: string; icon: IconName }[] = [
    { id: 'accounts', label: 'Accounts', icon: 'mail' },
    { id: 'addresses', label: 'Addresses', icon: 'user' },
    { id: 'signatures', label: 'Signatures', icon: 'pencil' },
    { id: 'templates', label: 'Templates', icon: 'file' },
    { id: 'rules', label: 'Rules', icon: 'layers' },
    { id: 'cleanup', label: 'Newsletter cleanup', icon: 'newspaper' },
    { id: 'productivity', label: 'Sending & screening', icon: 'shield' },
    { id: 'shared', label: 'Shared files', icon: 'download' },
    { id: 'calendar', label: 'Calendar', icon: 'calendar' },
    { id: 'notifications', label: 'Notifications', icon: 'bell' },
    { id: 'appearance', label: 'Appearance', icon: 'sliders' },
    { id: 'devices', label: 'Devices', icon: 'monitor' },
    { id: 'health', label: 'Server health', icon: 'check-circle' },
    ...(isDesktop() ? [{ id: 'desktop', label: 'Windows app', icon: 'monitor' as const }] : []),
  ];
  const backToMail = () => router.go({ name: 'mail', view: 'all_inboxes', threadId: null });
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.ctrlKey || e.metaKey || e.altKey) return;
    // Esc belongs to a field being edited or an open menu first.
    const t = e.target as HTMLElement | null;
    if (t?.closest('input, textarea, select, [contenteditable="true"], [aria-expanded="true"]'))
      return;
    backToMail();
  }
  const current = $derived(sections.find((x) => x.id === section)?.id ?? 'accounts');
</script>

<svelte:window {onkeydown} />

<div class="settings">
  <nav aria-label="Settings">
    <button class="item back" type="button" onclick={backToMail}>
      <Icon name="chevron-left" size={16} /><span class="lbl">Back to mail</span>
      <kbd class="m-kbd lbl">Esc</kbd>
    </button>
    <h2 class="cap">Settings</h2>
    {#each sections as sec (sec.id)}
      <button
        type="button"
        class="item"
        class:on={current === sec.id}
        aria-current={current === sec.id ? 'page' : undefined}
        onclick={() => router.go({ name: 'settings', section: sec.id })}
      >
        <Icon name={sec.icon} size={16} />{sec.label}
        {#if sec.id === 'health' && health.level !== 'ok'}<span
            class="hdot {health.level}"
            aria-label="Needs attention"
          ></span>{/if}
      </button>
    {/each}
  </nav>
  <main>
    {#key current}
      <div class="body">
        <div class="page">
          {#if current === 'accounts'}<Accounts />
          {:else if current === 'appearance'}<Appearance />
          {:else if current === 'addresses'}<Identities />
          {:else if current === 'signatures'}<Signatures />
          {:else if current === 'templates'}<Templates />
          {:else if current === 'rules'}<Rules />
          {:else if current === 'cleanup'}<Cleanup />
          {:else if current === 'productivity'}<Productivity />
          {:else if current === 'shared'}<SharedFiles />
          {:else if current === 'calendar'}<Calendar />
          {:else if current === 'notifications'}<Notifications />
          {:else if current === 'desktop'}<Desktop />
          {:else if current === 'health'}<Health />
          {:else}<Devices />{/if}
        </div>
      </div>
    {/key}
  </main>
</div>

<style>
  .hdot {
    width: 8px;
    height: 8px;
    margin-left: auto;
    border-radius: var(--radius-pill);
    background: var(--snooze);
  }
  .hdot.error {
    background: var(--danger);
  }
  .settings {
    display: flex;
    height: 100%;
  }
  nav {
    flex: none;
    width: var(--size-sidebar);
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-3);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 34px;
    padding: 0 var(--space-3) 0 10px;
    border-radius: var(--radius-md);
    color: var(--ink-muted);
    font-size: 14px;
    text-align: left;
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
  }
  .item:hover {
    background: var(--hover-fill);
    color: var(--ink);
  }
  .item.on {
    background: var(--active-fill);
    color: var(--ink);
    font-weight: 550;
  }
  .item.on :global(svg) {
    color: var(--accent);
  }
  .back {
    margin-bottom: var(--space-4);
  }
  .back .m-kbd {
    margin-left: auto;
  }
  .cap {
    margin: 0 var(--space-3) var(--space-2);
    color: var(--ink-subtle);
    font-size: 11px;
    line-height: 16px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  main {
    flex: 1;
    min-width: 0;
    margin: var(--space-3) var(--space-3) var(--space-3) 0;
    border-radius: var(--radius-lg);
    background: var(--bg-panel);
    box-shadow:
      0 0 0 1px var(--line),
      var(--shadow-sm);
    overflow-y: auto;
  }
  .body {
    max-width: 720px;
    margin: 0 auto;
    padding: var(--space-12) var(--space-8) var(--space-12);
  }
  .page {
    animation: m-rise var(--dur-base) var(--ease-out);
  }
  @media (max-width: 719px) {
    .settings {
      flex-direction: column;
    }
    nav {
      width: auto;
      flex-direction: row;
      align-items: center;
      gap: var(--space-1);
      padding: var(--space-2) var(--space-2);
      overflow-x: auto;
      scrollbar-width: none;
    }
    nav::-webkit-scrollbar {
      display: none;
    }
    .cap,
    .lbl {
      display: none;
    }
    .item {
      width: auto;
      flex: none;
      height: 36px;
      gap: 6px;
      padding: 0 10px;
      font-size: 13px;
      border-radius: var(--radius-pill);
      white-space: nowrap;
    }
    .back {
      margin: 0 var(--space-1) 0 0;
      padding: 0 10px;
    }
    main {
      flex: 1;
      min-height: 0;
      margin: 0;
      border-radius: 0;
    }
    .body {
      padding: var(--space-5) var(--space-4);
    }
  }
</style>
