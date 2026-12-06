<script lang="ts">
  import { addDays, monthGrid, sameDay, withDay, withTime } from '../schedule';
  import Dropdown from './Dropdown.svelte';
  import Icon from './Icon.svelte';

  /** A themed date and time chooser (the browser's own picker cannot be styled). `value` is epoch ms. */
  let { value = $bindable(), min }: { value: number; min: number } = $props();

  const today = $derived(new Date(min));
  let view = $state(new Date(value).getMonth() + new Date(value).getFullYear() * 12);
  const year = $derived(Math.floor(view / 12));
  const month = $derived(view % 12);
  const days = $derived(monthGrid(year, month));
  const chosen = $derived(new Date(value));
  const title = $derived(
    new Date(year, month, 1).toLocaleDateString([], { month: 'long', year: 'numeric' }),
  );
  const weekdays = monthGrid(2024, 0)
    .slice(0, 7)
    .map((d) => d.toLocaleDateString([], { weekday: 'narrow' }));
  const startOfToday = $derived(
    new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime(),
  );

  const pad = (n: number) => String(n).padStart(2, '0');
  const hours = Array.from({ length: 24 }, (_, h) => ({ value: String(h), label: pad(h) }));
  const minutes = $derived(
    [...new Set([...Array.from({ length: 12 }, (_, i) => i * 5), chosen.getMinutes()])]
      .sort((a, b) => a - b)
      .map((m) => ({ value: String(m), label: pad(m) })),
  );

  function onkeydown(e: KeyboardEvent) {
    const step =
      e.key === 'ArrowLeft'
        ? -1
        : e.key === 'ArrowRight'
          ? 1
          : e.key === 'ArrowUp'
            ? -7
            : e.key === 'ArrowDown'
              ? 7
              : 0;
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    const next = addDays(value, step);
    if (next < startOfToday) return;
    value = next;
    const d = new Date(next);
    view = d.getFullYear() * 12 + d.getMonth();
    queueMicrotask(() => document.querySelector<HTMLElement>('.day.chosen')?.focus());
  }
</script>

<div class="dt">
  <div class="head">
    <button
      type="button"
      class="nav"
      aria-label="Previous month"
      disabled={new Date(year, month, 0).getTime() < startOfToday}
      onclick={() => (view -= 1)}
    >
      <Icon name="chevron-left" size={16} />
    </button>
    <span class="title" aria-live="polite">{title}</span>
    <button type="button" class="nav" aria-label="Next month" onclick={() => (view += 1)}>
      <Icon name="chevron-right" size={16} />
    </button>
  </div>
  <div class="grid" role="grid" aria-label={title} tabindex="-1" {onkeydown}>
    {#each weekdays as w, i (i)}<span class="wd" aria-hidden="true">{w}</span>{/each}
    {#each days as d (d.getTime())}
      {@const past = d.getTime() < startOfToday}
      <button
        type="button"
        class="day"
        class:other={d.getMonth() !== month}
        class:chosen={sameDay(d, chosen)}
        class:today={sameDay(d, today)}
        disabled={past}
        aria-label={d.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}
        aria-pressed={sameDay(d, chosen)}
        tabindex={sameDay(d, chosen) ? 0 : -1}
        onclick={() => (value = withDay(value, d))}
      >
        {d.getDate()}
      </button>
    {/each}
  </div>
  <div class="time">
    <span>Time</span>
    <Dropdown
      up
      label="Hour"
      value={String(chosen.getHours())}
      options={hours}
      onchange={(v) => (value = withTime(value, Number(v), null))}
    />
    :
    <Dropdown
      up
      label="Minute"
      value={String(chosen.getMinutes())}
      options={minutes}
      onchange={(v) => (value = withTime(value, null, Number(v)))}
    />
  </div>
</div>

<style>
  .dt {
    display: grid;
    gap: var(--space-2);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .title {
    font-weight: 600;
    font-size: 13px;
    text-transform: capitalize;
  }
  .nav {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-muted);
  }
  .nav:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .nav:disabled {
    opacity: 0.35;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 2px;
    outline: none;
  }
  .wd {
    text-align: center;
    font-size: 11px;
    color: var(--ink-subtle);
    padding-bottom: var(--space-1);
  }
  .day {
    height: 32px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .day:hover:not(:disabled):not(.chosen) {
    background: var(--bg-hover);
  }
  .day.other {
    color: var(--ink-subtle);
  }
  .day.today:not(.chosen) {
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .day.chosen {
    background: var(--accent);
    color: var(--on-accent);
  }
  .day:disabled {
    opacity: 0.3;
  }
  .time {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding-top: var(--space-2);
    border-top: 1px solid var(--line);
    font-size: 13px;
    color: var(--ink-subtle);
  }
  .time span {
    margin-right: auto;
  }
  @media (pointer: coarse), (max-width: 640px) {
    .day,
    .nav {
      height: 44px;
    }
    .nav {
      width: 44px;
    }
  }
</style>
