<script lang="ts">
  import type { Snippet } from 'svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { router } from '../../lib/router.svelte';

  let {
    view,
    threadId,
    title,
    leading,
  }: { view: string; threadId: string | null; title: string; leading?: Snippet } = $props();
  const threads = $derived(mail.view(view));
</script>

<header>
  {@render leading?.()}
  <h1 class="t-heading">{title}</h1>
</header>
{#if threads.length === 0}
  {#if mail.ready && !mail.syncing}
    <EmptyState
      title={view === 'all_inboxes' ? "You're all done." : 'Nothing here yet.'}
      body={view === 'all_inboxes' ? 'Nothing left in your inbox.' : undefined}
    />
  {/if}
{:else}
  <ul>
    {#each threads.slice(0, 200) as t (t.id)}
      <li>
        <button
          class:sel={t.id === threadId}
          onclick={() => router.go({ name: 'mail', view, threadId: t.id })}
        >
          {t.subject}
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 44px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--line);
  }
  h1 {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: auto;
  }
  button {
    display: block;
    width: 100%;
    padding: var(--space-2) var(--space-4);
    border: 0;
    background: none;
    text-align: left;
  }
  .sel {
    background: var(--bg-selected);
  }
</style>
