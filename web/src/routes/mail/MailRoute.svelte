<script lang="ts">
  import Sidebar from '../../lib/components/Sidebar.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { router } from '../../lib/router.svelte';
  import { settings, LIST_MIN, LIST_MAX } from '../../lib/settings.svelte';
  import { viewport } from '../../lib/viewport.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { viewTitle } from '../../lib/store/model';
  import { library } from '../../lib/library/library.svelte';
  import { openSearch, savedViewOf } from '../../lib/search/search.svelte';
  import ListPane from './ListPane.svelte';
  import ReaderPane from './ReaderPane.svelte';
  import { ui } from '../../lib/ui.svelte';
  import { list } from '../../lib/list.svelte';
  import AgendaPanel from '../../lib/components/AgendaPanel.svelte';
  import { slotOpen } from '../../lib/motion';
  import { calendar } from '../../lib/calendar/calendar.svelte';

  let { view, threadId }: { view: string; threadId: string | null } = $props();

  const title = $derived(
    savedViewOf(view)
      ? (library.views.find((v) => v.id === savedViewOf(view))?.name ?? 'View')
      : viewTitle(view, mail.accounts, mail.mb),
  );
  const narrow = $derived(viewport.layout === 'narrow');
  /** Medium windows always show the icons-only sidebar. */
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

  // The Today panel needs room: wide windows only.
  const agendaOn = $derived(calendar.panelOn && viewport.layout === 'wide');
  $effect(() => calendar.watch());

  // --- sidebar: icons-only rail, or the drawer on narrow windows ---
  const collapsed = $derived(settings.value.sidebarCollapsed || rail);
  const split = $derived(settings.value.layout === 'split' && !narrow);

  $effect(() => {
    // `[` collapses the sidebar, or opens the drawer on narrow windows.
    ui.sidebarToggle = () => {
      if (narrow) ui.drawerOpen = !ui.drawerOpen;
      else settings.toggleSidebar();
    };
    return () => (ui.sidebarToggle = () => {});
  });

  // A conversation that leaves (done, deleted, moved, snoozed, marked unread) closes: back to the
  // list, or with the list beside the reader, on to the conversation the cursor moved to.
  $effect(() => {
    ui.threadsLeft = (ids) => {
      const r = router.route;
      if (r.name !== 'mail' || !r.threadId || !ids.includes(r.threadId)) return;
      const next = split && list.cursorId && !ids.includes(list.cursorId) ? list.cursorId : null;
      router.go({ name: 'mail', view: r.view, threadId: next });
    };
    return () => (ui.threadsLeft = () => {});
  });

  const sidebarProps = $derived({
    activeView: router.route.name === 'mail' ? view : '',
    oncompose: () => ui.compose(),
    onsearch: () => openSearch(),
  });
</script>

<div class="shell" class:narrow style:--list-w="{listWidth}px">
  {#if !narrow}
    <aside class="side" class:collapsed>
      <Sidebar
        {...sidebarProps}
        rail={collapsed}
        ontoggle={rail ? undefined : () => settings.toggleSidebar()}
      />
    </aside>
  {/if}

  <main class="panel">
    {#if split}
      <section class="list" aria-label="Messages">
        <ListPane {view} {threadId} {title} />
      </section>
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
      <section class="reader" aria-label="Reader">
        <ReaderPane {view} {threadId} {narrow} />
      </section>
    {:else if threadId}
      <!-- Single page: the conversation replaces the list. Esc or the sidebar goes back. -->
      <section class="page slide" aria-label="Conversation">
        <ReaderPane {view} {threadId} {narrow} />
      </section>
    {:else}
      <section class="page fade" aria-label="Messages">
        <div class="col">
          <ListPane {view} {threadId} {title}>
            {#snippet leading()}
              {#if narrow}
                <button class="menu" aria-label="Open menu" onclick={() => (ui.drawerOpen = true)}>
                  <Icon name="menu" size={18} />
                </button>
              {/if}
            {/snippet}
          </ListPane>
        </div>
      </section>
    {/if}
    {#if agendaOn}
      <div class="agenda-slot" transition:slotOpen={{ width: 280 }}>
        <AgendaPanel onclose={() => calendar.togglePanel()} />
      </div>
    {/if}
  </main>
</div>

{#if narrow && ui.drawerOpen}
  <button class="scrim" aria-label="Close menu" onclick={() => (ui.drawerOpen = false)}></button>
  <aside class="drawer" aria-label="Menu">
    <Sidebar {...sidebarProps} onnavigate={() => (ui.drawerOpen = false)} />
  </aside>
{/if}

<style>
  .shell {
    display: flex;
    height: 100%;
    min-width: 0;
  }
  .side {
    flex: none;
    width: var(--size-sidebar);
    min-width: 0;
    overflow: hidden;
    transition: width var(--dur-base) var(--ease-out);
  }
  .side.collapsed {
    width: 60px;
  }
  /* The main panel floats on the canvas gradient and lets a little of it through. */
  .panel {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    margin: var(--space-3) var(--space-3) var(--space-3) 0;
    border-radius: var(--radius-lg);
    background: var(--bg-panel);
    box-shadow:
      0 0 0 1px var(--line),
      var(--shadow-sm);
    overflow: hidden;
  }
  .agenda-slot {
    display: flex;
    flex: none;
    min-height: 0;
    width: 280px;
  }
  .narrow .panel {
    margin: 0;
    border-radius: 0;
  }
  .list,
  .reader,
  .page {
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .list {
    width: var(--list-w);
    flex: none;
  }
  .reader,
  .page {
    flex: 1;
  }
  /* Single-page list: readable measure on very wide windows. */
  .col {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    width: 100%;
  }
  .page.slide {
    animation: slide-in var(--dur-base) var(--ease-out);
  }
  .page.fade {
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  @keyframes slide-in {
    from {
      opacity: 0;
      transform: translateX(28px);
    }
  }
  .resizer {
    position: relative;
    width: 1px;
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
    border-radius: var(--radius-sm);
    color: var(--ink-muted);
  }
  .menu:hover {
    background: var(--hover-fill);
  }
  .scrim {
    padding: 0;
    position: fixed;
    inset: 0;
    /* A button does not stretch to its insets; without a size only a strip at the top caught taps. */
    width: 100%;
    height: 100%;
    background: var(--scrim);
    animation: m-fade var(--dur-fast) var(--ease-out);
    z-index: 20;
  }
  .drawer {
    position: fixed;
    inset: 0 auto 0 0;
    width: min(300px, 85vw);
    z-index: 21;
    background: var(--bg-canvas);
    box-shadow: var(--shadow-window);
    animation: slide var(--dur-base) var(--ease-out);
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
  }
</style>
