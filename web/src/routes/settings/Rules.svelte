<script lang="ts">
  import Button from '../../lib/components/Button.svelte';
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { library, newId } from '../../lib/library/library.svelte';
  import {
    ACTION_KINDS,
    CATEGORY_LABELS,
    CONDITION_KINDS,
    MAX_ACTIONS,
    MAX_CONDITIONS,
    blankRule,
    describe,
    problem,
  } from '../../lib/library/rules';
  import type { Action } from '../../lib/proto/Action';
  import type { Category } from '../../lib/proto/Category';
  import type { Condition } from '../../lib/proto/Condition';
  import type { Rule } from '../../lib/proto/Rule';
  import { mail } from '../../lib/sync/mail.svelte';

  let editing = $state<Rule | null>(null);
  let error = $state('');
  let tested = $state<string>('');
  let busy = $state(false);

  const ctx = $derived({ accounts: mail.accounts, mailboxes: mail.mailboxes });
  const rules = $derived(library.rules);
  const invalid = $derived(editing ? problem(editing) : null);

  const folders = $derived(
    mail.mailboxes
      .filter((m) => m.role !== 'snoozed' && m.role !== 'drafts')
      .map((m) => ({
        value: m.id,
        label:
          mail.accounts.length > 1
            ? `${mail.account(m.account_id)?.name ?? ''} · ${m.name}`
            : m.name,
      })),
  );
  const categories = Object.entries(CATEGORY_LABELS).map(([value, label]) => ({ value, label }));

  function edit(r?: Rule) {
    editing = r ? structuredClone($state.snapshot(r)) : blankRule(newId());
    error = '';
    tested = '';
  }

  async function run<T>(fn: () => Promise<T>, failure: string): Promise<T | undefined> {
    error = '';
    busy = true;
    try {
      return await fn();
    } catch (e) {
      error = e instanceof Error && e.message ? e.message : failure;
    } finally {
      busy = false;
    }
  }

  async function save() {
    if (!editing || invalid) return;
    const r = $state.snapshot(editing) as Rule;
    if (
      (await run(
        () => library.saveRule({ ...r, name: r.name.trim() }),
        'Could not save the rule.',
      )) !== undefined ||
      !error
    ) {
      if (!error) editing = null;
    }
  }
  async function remove(r: Rule) {
    await run(() => library.deleteRule(r.id), 'Could not delete the rule.');
  }
  async function toggle(r: Rule) {
    await run(() => library.saveRule({ ...r, enabled: !r.enabled }), 'Could not change the rule.');
  }
  async function move(r: Rule, delta: number) {
    const ids = rules.map((x) => x.id);
    const i = ids.indexOf(r.id);
    const j = i + delta;
    if (j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j]!, ids[i]!];
    await run(() => library.orderRules(ids), 'Could not change the order.');
  }
  async function test() {
    if (!editing || invalid) return;
    const n = await run(
      () => library.testRule($state.snapshot(editing!) as Rule),
      'Could not try the rule.',
    );
    if (n !== undefined)
      tested =
        n === 0
          ? 'None of your 200 newest inbox conversations match.'
          : `${n} of your 200 newest inbox conversations match.`;
  }

  function setKind<T extends Condition | Action>(list: T[], i: number, blank: T): void {
    list[i] = structuredClone(blank);
    tested = '';
  }
</script>

<section>
  <h2 class="s-title">Rules</h2>
  <p class="s-hint">
    Rules run on new mail as it reaches your inbox, in the order listed. They never touch mail that
    is already there. When you move a sender to another category, Mael keeps that as a rule too.
  </p>
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}

  {#if editing}
    {@const r = editing}
    <div class="s-card form">
      <label class="lbl" for="rule-name">Name</label>
      <input id="rule-name" class="input" bind:value={r.name} maxlength="120" />

      <div class="head">
        <span class="lbl">When</span>
        <Dropdown
          flat
          label="Match all or any condition"
          value={r.match_any ? 'any' : 'all'}
          options={[
            { value: 'all', label: 'all of these match' },
            { value: 'any', label: 'any of these match' },
          ]}
          onchange={(v) => (r.match_any = v === 'any')}
        />
      </div>
      {#each r.conditions as c, i (i)}
        <div class="line">
          <Dropdown
            label="Condition {i + 1}"
            value={c.field}
            options={CONDITION_KINDS.map((k) => ({ value: k.id, label: k.label }))}
            onchange={(v) =>
              setKind(r.conditions, i, CONDITION_KINDS.find((k) => k.id === v)!.blank)}
          />
          {#if c.field === 'from' || c.field === 'to' || c.field === 'subject_contains'}
            <input
              class="input grow"
              aria-label="Condition {i + 1} text"
              placeholder={c.field === 'subject_contains' ? 'invoice' : 'name or address'}
              maxlength="200"
              bind:value={c.value}
              oninput={() => (tested = '')}
            />
          {:else if c.field === 'has_attachment'}
            <Dropdown
              label="Has attachment"
              value={c.value ? 'yes' : 'no'}
              options={[
                { value: 'yes', label: 'has an attachment' },
                { value: 'no', label: 'has none' },
              ]}
              onchange={(v) => (c.value = v === 'yes')}
            />
          {:else if c.field === 'category'}
            <Dropdown
              label="Category"
              value={c.category}
              options={categories}
              onchange={(v) => (c.category = v as Category)}
            />
          {:else}
            <Dropdown
              label="Account"
              value={c.account_id}
              placeholder="Choose…"
              options={mail.accounts.map((a) => ({ value: a.id, label: a.name }))}
              onchange={(v) => (c.account_id = v)}
            />
          {/if}
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Remove condition {i + 1}"
            disabled={r.conditions.length === 1}
            onclick={() => (r.conditions.splice(i, 1), (tested = ''))}
          >
            <Icon name="x" size={14} />
          </Button>
        </div>
      {/each}
      <div>
        <Button
          variant="ghost"
          size="sm"
          disabled={r.conditions.length >= MAX_CONDITIONS}
          onclick={() => r.conditions.push({ field: 'from', value: '' })}
        >
          <Icon name="plus" size={14} />Add condition
        </Button>
      </div>

      <span class="lbl">Then</span>
      {#each r.actions as a, i (i)}
        <div class="line">
          <Dropdown
            label="Action {i + 1}"
            value={a.action}
            options={ACTION_KINDS.map((k) => ({ value: k.id, label: k.label }))}
            onchange={(v) => setKind(r.actions, i, ACTION_KINDS.find((k) => k.id === v)!.blank)}
          />
          {#if a.action === 'move' || a.action === 'label'}
            <Dropdown
              label="Folder"
              value={a.mailbox_id}
              placeholder="Choose a folder…"
              options={folders}
              onchange={(v) => (a.mailbox_id = v)}
            />
          {:else if a.action === 'set_category'}
            <Dropdown
              label="Category"
              value={a.category}
              options={categories}
              onchange={(v) => (a.category = v as Category)}
            />
          {/if}
          <span class="grow"></span>
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Remove action {i + 1}"
            disabled={r.actions.length === 1}
            onclick={() => r.actions.splice(i, 1)}
          >
            <Icon name="x" size={14} />
          </Button>
        </div>
      {/each}
      <div>
        <Button
          variant="ghost"
          size="sm"
          disabled={r.actions.length >= MAX_ACTIONS}
          onclick={() => r.actions.push({ action: 'mark_read' })}
        >
          <Icon name="plus" size={14} />Add action
        </Button>
      </div>

      {#if invalid}<p class="s-hint" role="status">{invalid}</p>{/if}
      {#if tested}<p class="s-hint" role="status">{tested}</p>{/if}
      <div class="actions">
        <Button variant="ghost" onclick={() => (editing = null)}>Cancel</Button>
        <Button disabled={!!invalid || busy} onclick={() => void test()}>Try it</Button>
        <Button variant="primary" disabled={!!invalid || busy} onclick={() => void save()}>
          Save
        </Button>
      </div>
    </div>
  {:else}
    <ul class="s-card" aria-label="Rules">
      {#each rules as r, i (r.id)}
        <li class="s-row rule" class:off={!r.enabled}>
          <input
            type="checkbox"
            aria-label="Rule {r.name} is on"
            checked={r.enabled}
            onchange={() => void toggle(r)}
          />
          <div class="grow">
            <div class="name">{r.name}</div>
            <div class="sub">{describe(r, ctx)}</div>
            {#if r.origin === 'category'}<div class="sub">Made from a category you chose.</div>{/if}
          </div>
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Move {r.name} up"
            title="Move up"
            disabled={i === 0}
            onclick={() => void move(r, -1)}
          >
            <Icon name="chevron-up" size={14} />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Move {r.name} down"
            title="Move down"
            disabled={i === rules.length - 1}
            onclick={() => void move(r, 1)}
          >
            <Icon name="chevron-down" size={14} />
          </Button>
          {#if r.origin !== 'category'}
            <Button variant="ghost" size="sm" onclick={() => edit(r)}>Edit</Button>
          {/if}
          <Button variant="ghost" size="sm" onclick={() => void remove(r)}>Delete</Button>
        </li>
      {:else}
        <li class="s-row"><div class="grow sub">No rules yet.</div></li>
      {/each}
    </ul>
    <Button variant="primary" onclick={() => edit()}><Icon name="plus" size={14} />New rule</Button>
  {/if}
</section>

<style>
  .form {
    display: grid;
    gap: var(--space-3);
    padding: var(--space-5);
  }
  .head,
  .line,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .actions {
    justify-content: flex-end;
  }
  .grow {
    flex: 1;
    min-width: 120px;
  }
  .rule.off .name,
  .rule.off .sub {
    opacity: 0.55;
  }
  .rule {
    flex-wrap: wrap;
  }
  @media (pointer: coarse), (max-width: 640px) {
    .rule :global(.btn),
    .line :global(.btn),
    .actions :global(.btn) {
      min-height: 44px;
      min-width: 44px;
    }
    input[type='checkbox'] {
      width: 24px;
      height: 24px;
    }
  }
</style>
