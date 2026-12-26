<script lang="ts">
  /**
   * "Insert availability": proposes free times from the person's calendars and hands the chosen ones
   * back as an HTML list for the editor. Read-only: nothing is booked or sent.
   */
  import { onMount } from 'svelte';
  import { api } from '../api';
  import { availabilityHtml, preselect } from '../calendar/availability';
  import { calendar } from '../calendar/calendar.svelte';
  import { ZONE, hours } from '../calendar/settings';
  import { deviceZone, slotText } from '../calendar/time';
  import { router } from '../router.svelte';
  import { settings } from '../settings.svelte';
  import type { FreeSlots } from '../proto/FreeSlots';
  import Button from './Button.svelte';
  import Dropdown from './Dropdown.svelte';

  let { oninsert, onclose }: { oninsert: (html: string) => void; onclose: () => void } = $props();

  const RANGE_OPTIONS = [3, 5, 7].map((n) => ({ value: String(n), label: `${n} working days` }));
  const CUSTOM = Array.from({ length: 48 }, (_, i) => (i + 1) * 5).map((m) => ({
    value: String(m),
    label: m >= 60 ? `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ''}` : `${m} min`,
  }));

  let days = $state(5);
  let duration = $state(30);
  let data = $state<FreeSlots | null>(null);
  let ticked = $state<number[]>([]);
  let loading = $state(true);
  let failed = $state(false);
  let seq = 0;

  const zone = $derived(data?.time_zone ?? hours(settings.prefs).zone);
  const chosen = $derived((data?.slots ?? []).filter((_, i) => ticked.includes(i)));

  async function load(retry = true) {
    const mine = ++seq;
    loading = true;
    failed = false;
    try {
      const q = new URLSearchParams({
        days: String(days),
        duration: String(duration),
        limit: '8',
        tz: hours(settings.prefs).zone,
      });
      const r = await api.get<FreeSlots>(`/agenda/free?${q}`);
      if (mine !== seq) return;
      data = r;
      ticked = [...preselect(r.slots, r.time_zone)];
      // Older than 15 minutes: the server is reading the calendar again, so look once more.
      const stale = r.synced_at === null || Date.now() - r.synced_at > 15 * 60_000;
      if (stale && retry) setTimeout(() => mine === seq && void load(false), 4000);
    } catch {
      if (mine === seq) failed = true;
    } finally {
      if (mine === seq) loading = false;
    }
  }

  // Fixed to the viewport, anchored under (or, when there is more room, above) the toolbar button,
  // and never taller than the room it has: the list scrolls, the buttons stay visible, also in
  // small and pop-out composer windows.
  let pop = $state<HTMLElement>();
  let pos = $state('');
  function place() {
    const host = pop?.parentElement;
    if (!host) return;
    const r = host.getBoundingClientRect();
    const below = window.innerHeight - r.bottom - 12;
    const above = r.top - 12;
    const up = below < 340 && above > below;
    const room = Math.max(160, up ? above : below);
    const right = Math.max(12, window.innerWidth - r.right);
    pos = `right:${right}px;max-height:${room}px;${
      up ? `bottom:${window.innerHeight - r.top + 4}px` : `top:${r.bottom + 4}px`
    }`;
  }

  onMount(() => {
    place();
    // The hours are in this zone; the first use saves the device's zone so every device agrees.
    if (typeof settings.prefs[ZONE] !== 'string') settings.setPref(ZONE, deviceZone());
    if (calendar.enabled) void load();
    else loading = false;
  });

  function setDays(n: number) {
    days = n;
    void load();
  }
  function setDuration(m: number) {
    duration = m;
    void load();
  }
  function toggle(i: number) {
    ticked = ticked.includes(i) ? ticked.filter((x) => x !== i) : [...ticked, i];
  }
  function insert() {
    if (!chosen.length) return;
    oninsert(availabilityHtml(chosen, zone));
    onclose();
  }
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onresize={place} />
<div
  class="pop"
  role="dialog"
  aria-label="Insert availability"
  tabindex="-1"
  onkeydown={onkey}
  bind:this={pop}
  style={pos}
>
  {#if !calendar.enabled}
    <p class="lead">Your calendar is not connected yet.</p>
    <p class="sub">
      Mael reads Google and Microsoft calendars (never writes). Reconnect an account to share it.
    </p>
    <div class="foot">
      <Button
        size="sm"
        onclick={() => {
          onclose();
          router.go({ name: 'settings', section: 'accounts' });
        }}
      >
        Open Settings → Accounts
      </Button>
    </div>
  {:else}
    <div class="group">
      <span class="cap">Next</span>
      <div class="pick">
        <Dropdown
          label="Look ahead"
          value={String(days)}
          options={RANGE_OPTIONS}
          onchange={(v) => setDays(Number(v))}
        />
      </div>
    </div>
    <div class="group">
      <span class="cap">Length</span>
      <div class="pick">
        <Dropdown
          label="Length"
          value={String(duration)}
          options={CUSTOM}
          onchange={(v) => setDuration(Number(v))}
        />
      </div>
    </div>

    <div class="list" aria-live="polite" aria-busy={loading}>
      {#if failed}
        <p class="sub">Could not load your free times.</p>
        <Button size="sm" onclick={() => load()}>Try again</Button>
      {:else if loading && !data}
        <p class="sub">Looking at your calendar…</p>
      {:else if data && data.slots.length === 0}
        <p class="sub">No free time of that length in the next {days} working days.</p>
        {#if days < 7}<Button size="sm" onclick={() => setDays(7)}>Look at 7 days</Button>{/if}
      {:else if data}
        <ul>
          {#each data.slots as s, i (s.start_ms)}
            <li>
              <label class="slot">
                <input type="checkbox" checked={ticked.includes(i)} onchange={() => toggle(i)} />
                <span>{slotText(s.start_ms, s.end_ms, data.time_zone)}</span>
              </label>
            </li>
          {/each}
        </ul>
        <p class="zone">Times in {data.time_zone}</p>
      {/if}
    </div>

    <div class="foot">
      <Button size="sm" variant="ghost" onclick={onclose}>Cancel</Button>
      <Button size="sm" variant="primary" disabled={!chosen.length} onclick={insert}>
        Insert{chosen.length ? ` ${chosen.length}` : ''}
      </Button>
    </div>
  {/if}
</div>

<style>
  .pop {
    position: fixed;
    z-index: 20;
    width: 320px;
    max-width: calc(100vw - 24px);
    padding: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    background: var(--bg-raised);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-window);
    font-size: 13px;
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .group {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex-wrap: wrap;
  }
  .cap {
    width: 48px;
    color: var(--ink-muted);
    font-size: 12px;
  }
  .pick {
    flex: 1;
    min-width: 0;
  }
  /* The list takes whatever height is left, so the buttons below it are always visible. */
  .list {
    flex: 1 1 auto;
    min-height: 0;
    max-height: 280px;
    overflow-y: auto;
  }
  .group,
  .foot,
  .zone {
    flex: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .slot {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 44px;
    padding: 0 var(--space-1);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .slot:hover {
    background: var(--bg-hover);
  }
  .lead {
    margin: 0;
    font-weight: 600;
  }
  .sub,
  .zone {
    margin: 0 0 var(--space-2);
    color: var(--ink-muted);
  }
  .zone {
    font-size: 12px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
