<script lang="ts">
  import Sidebar from '../../lib/components/Sidebar.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { router } from '../../lib/router.svelte';
  import { settings, LIST_MIN, LIST_MAX } from '../../lib/settings.svelte';
  import { viewport } from '../../lib/viewport.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { viewTitle } from '../../lib/store/model';
  import ListPane from './ListPane.svelte';
  import ReaderPane from './ReaderPane.svelte';
  import { ui } from '../../lib/ui.svelte';

  let { view, threadId }: { view: string; threadId: string | null } = $props();

  const title = $derived(viewTitle(view, mail.accounts, mail.mb));
  const narrow = $derived(viewport.layout === 'narrow');
  const rail = $derived(viewport.layout === 'medium');

  $effect(() => {
    document.title = `${title} · Mael`;
  });

  // --- resizable list pane ---
  let dragWidth = $state<number | null>(null);
  const listWidth = $derived(dragWidth ?? settings.value.listWidth);
  const clamp = (n: number) => Math.min(LIST_MAX, Math.max(LIST_MIN, Math.round(n)));

  function startDrag(e: PointerEvent) {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const start = settings.value.listWidth;
    const move = (ev: PointerEvent) => (dragWidth = clamp(start + ev.clientX - startX));
    const up = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
      if (dragWidth !== null) settings.set('listWidth', dragWidth);
      dragWidth = null;
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
  }

  function resizeKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 48 : 16;
    if (e.key === 'ArrowLeft') settings.set('listWidth', clamp(listWidth - step));
    else if (e.key === 'ArrowRight') settings.set('listWidth', clamp(listWidth + step));
    else return;
    e.preventDefault();
  }

  // --- rail overlay and narrow drawer ---
  let overlayOpen = $state(false);
  let overlayTimer: ReturnType<typeof setTimeout> | undefined;
  const hoverRail = (on: boolean) => {
    clearTimeout(overlayTimer);
    overlayTimer = setTimeout(() => (overlayOpen = on), on ? 250 : 120);
  };

  $effect(() => {
    // `[` toggles the expanded sidebar overlay on the medium layout and the drawer on narrow ones.
    ui.sidebarToggle = () => {
      overlayOpen = !overlayOpen;
      ui.drawerOpen = !ui.drawerOpen;
    };
    return () => (ui.sidebarToggle = () => {});
  });

  const sidebarProps = $derived({
    activeView: router.route.name === 'mail' ? view : '',
    oncompose: () => ui.compose(),
    onsearch: () => ui.openPalette(),
  });
</script>

<div
  class="mail"
  class:wide={viewport.layout === 'wide'}
  class:rail
  class:narrow
  style:--list-w="{listWidth}px"
>
  {#if !narrow}
    <aside
      class="side"
      onmouseenter={() => rail && hoverRail(true)}
      onmouseleave={() => rail && hoverRail(false)}
    >
      <Sidebar {...sidebarProps} {rail} />
      {#if rail && overlayOpen}
        <div class="overlay" role="presentation">
          <Sidebar {...sidebarProps} onnavigate={() => (overlayOpen = false)} />
        </div>
      {/if}
    </aside>
  {/if}

  {#if !narrow || !threadId}
    <section class="list" aria-label="Messages">
      <ListPane {view} {threadId} {title}>
        {#snippet leading()}
          {#if narrow}
            <button class="menu" aria-label="Open menu" onclick={() => (ui.drawerOpen = true)}>
              <Icon name="menu" size={18} />
            </button>
          {/if}
        {/snippet}
      </ListPane>
    </section>
  {/if}

  {#if !narrow}
    <div
      class="resizer"
      role="slider"
      aria-orientation="vertical"
      aria-label="Resize message list"
      aria-valuemin={LIST_MIN}
      aria-valuemax={LIST_MAX}
      aria-valuenow={listWidth}
      tabindex="0"
      onpointerdown={startDrag}
      onkeydown={resizeKey}
    ></div>
  {/if}

  {#if !narrow || threadId}
    <section class="reader" aria-label="Reader">
      <ReaderPane {view} {threadId} {narrow} />
    </section>
  {/if}
</div>

{#if narrow && ui.drawerOpen}
  <button class="scrim" aria-label="Close menu" onclick={() => (ui.drawerOpen = false)}></button>
  <aside class="drawer" aria-label="Menu">
    <Sidebar {...sidebarProps} onnavigate={() => (ui.drawerOpen = false)} />
  </aside>
{/if}

<style>
  .mail {
    display: grid;
    grid-template-columns: var(--size-sidebar) var(--list-w) 1px minmax(0, 1fr);
    height: 100%;
    background: var(--bg);
    min-width: 0;
  }
  .mail.rail {
    grid-template-columns: 56px var(--list-w) 1px minmax(0, 1fr);
  }
  .mail.narrow {
    grid-template-columns: minmax(0, 1fr);
  }
  .side {
    position: relative;
    z-index: 5;
    border-right: 1px solid var(--line);
    min-width: 0;
  }
  .overlay {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--size-sidebar);
    box-shadow: var(--shadow-pop);
    animation: m-pop var(--dur-fast) var(--ease-out);
    transform-origin: left center;
  }
  .list,
  .reader {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .resizer {
    position: relative;
    background: var(--line);
    cursor: col-resize;
    touch-action: none;
  }
  /* A wider invisible hit area around the 1px divider. */
  .resizer::before {
    content: '';
    position: absolute;
    inset: 0 -4px;
  }
  .resizer:hover,
  .resizer:focus-visible {
    background: var(--accent);
    outline: none;
  }
  .menu {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-muted);
  }
  .menu:hover {
    background: var(--bg-hover);
  }
  .scrim {
    border: 0;
    padding: 0;
    position: fixed;
    inset: 0;
    background: var(--scrim);
    animation: m-fade var(--dur-fast) var(--ease-out);
    z-index: 20;
  }
  .drawer {
    position: fixed;
    inset: 0 auto 0 0;
    width: min(300px, 85vw);
    z-index: 21;
    box-shadow: var(--shadow-window);
    animation: slide var(--dur-base) var(--ease-out);
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
  }
</style>
