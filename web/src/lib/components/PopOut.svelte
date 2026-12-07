<script lang="ts">
  /** What a pop-out window shows: one conversation, or one composer filling the window. */
  import { composer } from '../compose/compose.svelte';
  import { desktop } from '../platform/desktop.svelte';
  import { mail } from '../sync/mail.svelte';
  import { ui } from '../ui.svelte';
  import ThreadView from './ThreadView.svelte';

  const params = new URLSearchParams(location.search);
  const kind = params.get('popout');
  const id = params.get('id');

  let opened = false;
  // Open the composer once the cached drafts and identities are loaded; close the window when it ends.
  $effect(() => {
    if (kind !== 'compose' || !mail.ready) return;
    if (!opened) {
      opened = true;
      ui.compose(id ? { kind: 'draft', draftId: id } : { kind: 'new' });
      return;
    }
    if (composer.windows.length === 0) desktop.closeWindow();
  });
  // A conversation window closes once its conversation leaves (done, deleted, moved…).
  $effect(() => {
    if (kind !== 'thread' || !id) return;
    ui.threadsLeft = (ids) => {
      // A moment's grace so the op is queued in the shared cache before the window goes.
      if (ids.includes(id)) setTimeout(() => desktop.closeWindow(), 500);
    };
    return () => (ui.threadsLeft = () => {});
  });
  // A full-window composer: the dock's "full" mode.
  $effect(() => {
    for (const w of composer.windows) if (w.mode !== 'full') composer.setMode(w.id, 'full');
  });
</script>

{#if kind === 'thread' && id}
  {#if mail.ready}
    <div class="thread"><ThreadView threadId={id} view="all_inboxes" narrow={false} /></div>
  {/if}
{/if}

<style>
  .thread {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-raised);
  }
</style>
