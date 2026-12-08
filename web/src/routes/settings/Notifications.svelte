<script lang="ts">
  import Button from '../../lib/components/Button.svelte';
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { saveQuiet } from '../../lib/notify/settings';
  import {
    ALL_CATEGORIES,
    DEFAULT_QUIET,
    NOTIFY_CATEGORIES,
    NOTIFY_MUTED_ACCOUNTS,
    NOTIFY_VIPS,
    policyFrom,
  } from '../../lib/notify/policy';

  const policy = $derived(policyFrom(settings.prefs));
  const quiet = $derived(policy.quiet ?? DEFAULT_QUIET);

  const categoryText: Record<string, [string, string]> = {
    people: ['People', 'Real conversations with a person.'],
    invitations: ['Invitations', 'Calendar invitations and replies to them.'],
    notifications: ['Notifications', 'Receipts, alerts and automatic messages.'],
    newsletters: ['Newsletters', 'Mailing lists and promotions.'],
  };

  function setCategory(c: string, on: boolean) {
    const next = ALL_CATEGORIES.filter((x) => (x === c ? on : policy.categories.includes(x)));
    settings.setPref(NOTIFY_CATEGORIES, next);
  }
  function setAccount(id: string, on: boolean) {
    const muted = policy.mutedAccounts.filter((a) => a !== id);
    settings.setPref(NOTIFY_MUTED_ACCOUNTS, on ? muted : [...muted, id]);
  }

  let vip = $state('');
  let vipError = $state('');
  function addVip() {
    const e = vip.trim().toLowerCase();
    if (!/^[^\s@<>,"]+@[^\s@<>,"]+$/.test(e)) {
      vipError = 'Enter an email address.';
      return;
    }
    vipError = '';
    if (!policy.vips.includes(e)) settings.setPref(NOTIFY_VIPS, [...policy.vips, e]);
    vip = '';
  }

  const pad = (n: number) => String(n).padStart(2, '0');
  const times = Array.from({ length: 48 }, (_, i) => {
    const m = i * 30;
    return { value: String(m), label: `${pad(Math.floor(m / 60))}:${pad(m % 60)}` };
  });
  const days = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  const dayOn = (d: number) => quiet.days.length === 0 || quiet.days.includes(d);
  function toggleDay(d: number) {
    const all = [0, 1, 2, 3, 4, 5, 6];
    const current = quiet.days.length ? quiet.days : all;
    const next = current.includes(d) ? current.filter((x) => x !== d) : [...current, d].sort();
    // Every day selected is stored as "every day" (an empty list).
    saveQuiet({ ...quiet, days: next.length === 7 ? [] : next });
  }
</script>

<section>
  <h2 class="s-title">Notifications</h2>
  <p class="s-hint">
    Kept on your Mael server, so the same choices apply to push notifications on your phone and to
    notifications in the Windows app. Muted conversations and held senders never notify.
  </p>

  <h3 class="s-label">What notifies</h3>
  <div class="s-card">
    {#each ALL_CATEGORIES as c (c)}
      <div class="s-row">
        <label class="grow" for="n-cat-{c}">
          <div class="name">{categoryText[c]![0]}</div>
          <div class="sub">{categoryText[c]![1]}</div>
        </label>
        <input
          id="n-cat-{c}"
          type="checkbox"
          checked={policy.categories.includes(c)}
          onchange={(e) => setCategory(c, e.currentTarget.checked)}
        />
      </div>
    {/each}
  </div>

  <h3 class="s-label">Accounts</h3>
  <div class="s-card">
    {#each mail.accounts as a (a.id)}
      <div class="s-row">
        <label class="grow" for="n-acc-{a.id}">
          <div class="name">{a.name}</div>
          <div class="sub">{a.email}</div>
        </label>
        <input
          id="n-acc-{a.id}"
          type="checkbox"
          checked={!policy.mutedAccounts.includes(a.id)}
          onchange={(e) => setAccount(a.id, e.currentTarget.checked)}
        />
      </div>
    {:else}
      <div class="s-row"><div class="grow sub">Add an account first.</div></div>
    {/each}
  </div>

  <h3 class="s-label">VIP senders</h3>
  <p class="s-hint">
    Mail from these addresses always notifies, whatever the category, account or quiet hours.
  </p>
  <div class="s-card">
    {#each policy.vips as v (v)}
      <div class="s-row">
        <div class="grow name">{v}</div>
        <Button
          variant="ghost"
          size="sm"
          icon
          aria-label="Remove {v}"
          title="Remove"
          onclick={() =>
            settings.setPref(
              NOTIFY_VIPS,
              policy.vips.filter((x) => x !== v),
            )}
        >
          <Icon name="x" size={14} />
        </Button>
      </div>
    {/each}
    <form
      class="s-row"
      onsubmit={(e) => {
        e.preventDefault();
        addVip();
      }}
    >
      <label class="field grow">
        <span class="sr-only">Add a VIP sender</span>
        <input
          type="text"
          inputmode="email"
          autocomplete="off"
          placeholder="name@example.com"
          aria-invalid={vipError ? 'true' : undefined}
          bind:value={vip}
        />
      </label>
      <Button type="submit" size="sm">Add</Button>
    </form>
    {#if vipError}<p class="field-error" role="alert">{vipError}</p>{/if}
  </div>

  <h3 class="s-label">Quiet hours</h3>
  <div class="s-card">
    <div class="s-row">
      <label class="grow" for="n-quiet">
        <div class="name">Pause notifications</div>
        <div class="sub">
          Mail that arrives in this window waits silently in your inbox. Notifications resume when
          it ends.
        </div>
      </label>
      <input
        id="n-quiet"
        type="checkbox"
        checked={quiet.enabled}
        onchange={(e) => saveQuiet({ ...quiet, enabled: e.currentTarget.checked })}
      />
    </div>
    {#if quiet.enabled}
      <div class="s-row">
        <div class="grow name">From</div>
        <Dropdown
          label="Quiet hours start"
          value={String(quiet.start_min)}
          options={times}
          onchange={(v) => saveQuiet({ ...quiet, start_min: Number(v) })}
        />
        <span class="sub">to</span>
        <Dropdown
          label="Quiet hours end"
          value={String(quiet.end_min)}
          options={times}
          onchange={(v) => saveQuiet({ ...quiet, end_min: Number(v) })}
        />
      </div>
      <div class="s-row">
        <div class="grow">
          <div class="name">Days</div>
          <div class="sub">A night belongs to the day it starts on.</div>
        </div>
        <div class="days" role="group" aria-label="Days">
          {#each days as d, i (d)}
            <button type="button" class="day" aria-pressed={dayOn(i)} onclick={() => toggleDay(i)}>
              {d}
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
  .days {
    display: flex;
    gap: var(--space-1);
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .day {
    min-width: 44px;
    height: 32px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-md);
    font-size: 12px;
    font-weight: 500;
    color: var(--ink-muted);
    background: var(--bg-inset);
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
  }
  .day[aria-pressed='true'] {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
</style>
