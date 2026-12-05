<script lang="ts">
  import { router } from '../../lib/router.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import type { IconName } from '../../lib/components/icons';
  import Accounts from './Accounts.svelte';
  import Appearance from './Appearance.svelte';
  import Devices from './Devices.svelte';

  let { section }: { section: string } = $props();

  const sections: { id: string; label: string; icon: IconName }[] = [
    { id: 'accounts', label: 'Accounts', icon: 'mail' },
    { id: 'appearance', label: 'Appearance', icon: 'sliders' },
    { id: 'devices', label: 'Devices', icon: 'monitor' },
  ];
  const current = $derived(sections.find((s) => s.id === section)?.id ?? 'accounts');
</script>

<div class="settings">
  <nav aria-label="Settings">
    <button
      class="back"
      type="button"
      onclick={() => router.go({ name: 'mail', view: 'all_inboxes', threadId: null })}
    >
      <Icon name="chevron-left" size={16} />Back to mail
    </button>
    {#each sections as s (s.id)}
      <button
        type="button"
        class:on={current === s.id}
        aria-current={current === s.id ? 'page' : undefined}
        onclick={() => router.go({ name: 'settings', section: s.id })}
      >
        <Icon name={s.icon} size={16} />{s.label}
      </button>
    {/each}
  </nav>
  <main>
    <div class="body">
      {#key current}
        <div class="page">
          {#if current === 'accounts'}<Accounts />
          {:else if current === 'appearance'}<Appearance />
          {:else}<Devices />{/if}
        </div>
      {/key}
    </div>
  </main>
</div>

<style>
  .settings {
    display: grid;
    grid-template-columns: var(--size-sidebar) 1fr;
    height: 100dvh;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-3);
    background: var(--bg-sidebar);
    border-right: 1px solid var(--line);
  }
  nav button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 32px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-sm);
    color: var(--ink-muted);
    font-size: 14px;
    text-align: left;
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  nav button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  nav button.on {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .back {
    margin-bottom: var(--space-3);
  }
  main {
    overflow-y: auto;
  }
  .body {
    max-width: 760px;
    padding: var(--space-8) var(--space-8) var(--space-12);
  }
  .page {
    animation: m-rise var(--dur-base) var(--ease-out);
  }
  @media (max-width: 720px) {
    .settings {
      grid-template-columns: 1fr;
      grid-template-rows: auto 1fr;
    }
    nav {
      flex-direction: row;
      flex-wrap: wrap;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
    .back {
      margin: 0;
    }
    .body {
      padding: var(--space-5) var(--space-4);
    }
  }
</style>
