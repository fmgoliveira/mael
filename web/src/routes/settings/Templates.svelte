<script lang="ts">
  import Button from '../../lib/components/Button.svelte';
  import { toPlainText } from '../../lib/editor/serialize';
  import { library, newId } from '../../lib/library/library.svelte';
  import type { Template } from '../../lib/proto/Template';

  interface Draft {
    id: string;
    name: string;
    subject: string;
    text: string;
  }
  let editing = $state<Draft | null>(null);
  let error = $state('');

  const esc = (v: string) => v.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  /** Plain paragraphs → HTML. Variables like {first_name} pass through untouched. */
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
    Insert a template from the composer. <code>{'{first_name}'}</code>,
    <code>{'{name}'}</code> and <code>{'{email}'}</code> are filled from the first recipient.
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
  textarea {
    height: auto;
    min-height: 180px;
    padding: var(--space-2) var(--space-3);
    resize: vertical;
  }
</style>
