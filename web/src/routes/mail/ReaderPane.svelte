<script lang="ts">
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { router } from '../../lib/router.svelte';

  let { view, threadId, narrow }: { view: string; threadId: string | null; narrow: boolean } =
    $props();
  const thread = $derived(threadId ? mail.thread(threadId) : undefined);
</script>

{#if narrow}
  <header>
    <button aria-label="Back" onclick={() => router.go({ name: 'mail', view, threadId: null })}>
      <Icon name="chevron-left" size={18} />
    </button>
  </header>
{/if}
{#if thread}
  <div class="body"><h2 class="t-title">{thread.subject}</h2></div>
{:else}
  <EmptyState title="No conversation selected" body="Pick one from the list to read it." />
{/if}

<style>
  header {
    height: 44px;
    display: flex;
    align-items: center;
    padding: 0 var(--space-2);
    border-bottom: 1px solid var(--line);
  }
  header button {
    border: 0;
    background: none;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
  }
  .body {
    padding: var(--space-6) var(--space-8);
  }
</style>
