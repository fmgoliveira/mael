<script lang="ts">
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import { calendar, PANEL_PREF } from '../../lib/calendar/calendar.svelte';
  import {
    BUFFER,
    DAY_NAMES,
    HALF_HOURS,
    WORK_DAYS,
    WORK_END,
    WORK_START,
    ZONE,
    hours,
    zoneOptions,
  } from '../../lib/calendar/settings';
  import { settings } from '../../lib/settings.svelte';

  const h = $derived(hours(settings.prefs));
  const zones = $derived(zoneOptions(h.zone));
  const buffers = [0, 5, 10, 15, 30].map((m) => ({
    value: String(m),
    label: m === 0 ? 'None' : `${m} minutes`,
  }));

  function toggleDay(iso: number) {
    const next = h.days.includes(iso) ? h.days.filter((d) => d !== iso) : [...h.days, iso];
    // At least one working day, or there is nothing to offer.
    if (next.length) settings.setPref(WORK_DAYS, next.sort());
  }
</script>

<section>
  <h2 class="s-title">Calendar</h2>
  <p class="s-hint">
    Mael reads your Google and Microsoft calendars to show your day and to warn about clashing
    invitations. It never creates, changes or deletes events.
  </p>

  <div class="s-card">
    <div class="s-row">
      <label class="grow" for="agenda-panel">
        <div class="name">Show the agenda beside your mail</div>
        <div class="sub">
          {calendar.enabled
            ? 'Today’s events, and tomorrow’s once today is over.'
            : 'Available once an account shares its calendar (Settings → Accounts).'}
        </div>
      </label>
      <input
        id="agenda-panel"
        type="checkbox"
        disabled={!calendar.enabled}
        checked={settings.prefs[PANEL_PREF] !== false}
        onchange={(e) => settings.setPref(PANEL_PREF, e.currentTarget.checked)}
      />
    </div>
  </div>

  <h3 class="s-label">Working hours</h3>
  <p class="s-hint">Used when you insert free times into a message.</p>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">Working days</div>
      </div>
      <div class="days" role="group" aria-label="Working days">
        {#each DAY_NAMES as name, i (name)}
          <button
            type="button"
            class="day"
            class:on={h.days.includes(i + 1)}
            aria-pressed={h.days.includes(i + 1)}
            onclick={() => toggleDay(i + 1)}
          >
            {name}
          </button>
        {/each}
      </div>
    </div>
    <div class="s-row">
      <div class="grow"><div class="name">Day starts</div></div>
      <Dropdown
        label="Day starts"
        value={h.start}
        options={HALF_HOURS}
        onchange={(v) => settings.setPref(WORK_START, v)}
      />
    </div>
    <div class="s-row">
      <div class="grow"><div class="name">Day ends</div></div>
      <Dropdown
        label="Day ends"
        value={h.end}
        options={HALF_HOURS}
        onchange={(v) => settings.setPref(WORK_END, v)}
      />
    </div>
    <div class="s-row">
      <div class="grow">
        <div class="name">Gap around meetings</div>
        <div class="sub">Kept free before and after every event.</div>
      </div>
      <Dropdown
        label="Gap around meetings"
        value={String(h.buffer)}
        options={buffers}
        onchange={(v) => settings.setPref(BUFFER, Number(v))}
      />
    </div>
    <div class="s-row">
      <div class="grow">
        <div class="name">Time zone</div>
        <div class="sub">The hours above are in this zone, and it is named in the message.</div>
      </div>
      <Dropdown
        label="Time zone"
        value={h.zone}
        options={zones}
        onchange={(v) => settings.setPref(ZONE, v)}
      />
    </div>
  </div>
</section>

<style>
  .days {
    display: flex;
    gap: var(--space-1);
    flex-wrap: wrap;
  }
  .day {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-md);
    box-shadow: inset 0 0 0 1px var(--line-strong);
    color: var(--ink-muted);
    font-size: 13px;
  }
  .day.on {
    background: var(--accent-soft);
    color: var(--accent-ink);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .day:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
