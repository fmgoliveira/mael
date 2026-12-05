<script lang="ts">
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import ThreadView from '../../lib/components/ThreadView.svelte';

  let { view, threadId, narrow }: { view: string; threadId: string | null; narrow: boolean } =
    $props();
</script>

{#if threadId}
  <ThreadView {threadId} {view} {narrow} />
{:else}
  <EmptyState title="No conversation selected" body="Pick one from the list to read it." />
{/if}
