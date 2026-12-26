<script lang="ts">
  import Button from '../../lib/components/Button.svelte';
  import { toPlainText } from '../../lib/editor/serialize';
  import { library, newId } from '../../lib/library/library.svelte';
  import type { Template } from '../../lib/proto/Template';
  import {
    BUILTIN_HELP,
    blanksFor,
    detect,
    resolveTemplate,
    sampleContext,
  } from '../../lib/compose/template-vars';

  interface Draft {
    id: string;
    name: string;
    subject: string;
    text: string;
  }
  let editing = $state<Draft | null>(null);
  let error = $state('');
  let help = $state(false);
  let preview = $state(false);

  const found = $derived(editing ? detect(editing.subject + '\n' + editing.text) : []);
  /** Sample values for the preview: blanks show their default, or their label in brackets. */
  const previewText = $derived.by(() => {
    if (!editing) return { subject: '', body: '' };
    const ctx = sampleContext();
    const texts = [editing.subject, editing.text];
    const values = Object.fromEntries(
      blanksFor(texts, ctx).map((b) => [b.key, b.default || `[${b.label}]`]),
    );
    return {
      subject: resolveTemplate(editing.subject, ctx, values, false),
      body: resolveTemplate(editing.text, ctx, values, false),
    };
  });

  const esc = (v: string) => v.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  /** Plain paragraphs → HTML. Variables like {{first_name}} pass through untouched. */
  const toHtml = (t: string) =>
    t
      .split(/\n{2,}/)
      .map((p) => `<p>${esc(p.trim()).replace(/\n/g, '<br>')}</p>`)
      .join('');

  function edit(t?: Template) {
    editing = t
      ? { id: t.id, name: t.name, subject: t.subject ?? '', text: toPlainText(t.html) }
      : { id: newId(), name: '', subject: '', text: '' };
  }
  async function save() {
    if (!editing) return;
    if (!editing.name.trim()) {
      error = 'Give the template a name.';
      return;
    }
    try {
      await library.saveTemplate({
        id: editing.id,
        name: editing.name.trim(),
        subject: editing.subject.trim() || null,
        html: toHtml(editing.text),
      });
      editing = null;
      error = '';
    } catch {
      error = 'Could not save the template.';
    }
  }
  async function remove(t: Template) {
    try {
      await library.deleteTemplate(t.id);
    } catch {
      error = 'Could not delete the template.';
    }
  }
</script>

<section>
  <h2 class="s-title">Templates</h2>
  <p class="s-hint">
    Insert a template from the composer. Variables such as <code>{'{{first_name}}'}</code> are filled
    in when it is inserted.
  </p>
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}

  {#if editing}
    <div class="s-card form">
      <label class="lbl" for="tpl-name">Name</label>
      <input id="tpl-name" class="input" bind:value={editing.name} />
      <label class="lbl" for="tpl-subject">Subject (optional)</label>
      <input id="tpl-subject" class="input" bind:value={editing.subject} />
      <label class="lbl" for="tpl-body">Message</label>
      <textarea id="tpl-body" class="input" rows="9" bind:value={editing.text}></textarea>
      {#if found.length}
        <ul class="chips" aria-label="Variables in this template">
          {#each found as v (v.token)}
            <li class="chip" class:bad={v.kind === 'unknown'}>
              <code>{'{{' + v.token + '}}'}</code>
              {#if v.kind === 'unknown'}<span>unknown, left as typed</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
      <div class="tools">
        <Button size="sm" variant="ghost" aria-expanded={help} onclick={() => (help = !help)}>
          Variables help
        </Button>
        <Button
          size="sm"
          variant="ghost"
          aria-pressed={preview}
          onclick={() => (preview = !preview)}
        >
          Preview with sample values
        </Button>
      </div>
      {#if help}
        <div class="pop" role="region" aria-label="Variables help">
          <dl>
            {#each Object.entries(BUILTIN_HELP) as [k, d] (k)}
              <dt><code>{'{{' + k + '}}'}</code></dt>
              <dd>{d}</dd>
            {/each}
            <dt><code>{'{{?label}}'}</code></dt>
            <dd>Asks for a value when the template is inserted</dd>
            <dt><code>{'{{?label|default}}'}</code></dt>
            <dd>Same, with a suggested value</dd>
            <dt><code>{'\\{{'}</code></dt>
            <dd>Keeps the braces as typed</dd>
          </dl>
        </div>
      {/if}
      {#if preview}
        <div class="pop preview" role="region" aria-label="Preview">
          {#if previewText.subject}<strong>{previewText.subject}</strong>{/if}
          <p>{previewText.body}</p>
        </div>
      {/if}
      <div class="actions">
        <Button variant="ghost" onclick={() => (editing = null)}>Cancel</Button>
        <Button variant="primary" onclick={save}>Save</Button>
      </div>
    </div>
  {:else}
    <ul class="s-card">
      {#each library.templates as t (t.id)}
        <li class="s-row">
          <span class="grow">{t.name}</span>
          <Button size="sm" variant="ghost" onclick={() => edit(t)}>Edit</Button>
          <Button size="sm" variant="danger" onclick={() => remove(t)}>Delete</Button>
        </li>
      {:else}
        <li class="s-row"><span class="empty">No templates yet.</span></li>
      {/each}
    </ul>
    <div class="actions">
      <Button variant="primary" onclick={() => edit()}>New template</Button>
    </div>
  {/if}
</section>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
  .grow {
    flex: 1;
  }
  .empty,
  .lbl {
    color: var(--ink-muted);
    font-size: 12px;
  }
  .tools {
    display: flex;
    gap: var(--space-2);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: 2px var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-size: 12px;
  }
  .chip.bad {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .pop {
    padding: var(--space-3);
    border-radius: var(--radius-md);
    background: var(--bg-inset);
    font-size: 13px;
  }
  .pop p {
    margin: 0;
    white-space: pre-wrap;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-1) var(--space-3);
    margin: 0;
  }
  dd {
    margin: 0;
    color: var(--ink-muted);
  }
  textarea {
    height: auto;
    min-height: 180px;
    padding: var(--space-2) var(--space-3);
    resize: vertical;
  }
</style>
