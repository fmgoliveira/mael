<script lang="ts">
  import Button from '../../lib/components/Button.svelte';
  import { library, newId } from '../../lib/library/library.svelte';
  import { settings } from '../../lib/settings.svelte';
  import type { Signature } from '../../lib/proto/Signature';

  let editing = $state<Signature | null>(null);
  let error = $state('');

  const blank = (): Signature => ({ id: newId(), name: '', html: '' });

  async function save() {
    if (!editing) return;
    if (!editing.name.trim()) {
      error = 'Give the signature a name.';
      return;
    }
    try {
      await library.saveSignature({ ...editing, name: editing.name.trim() });
      editing = null;
      error = '';
    } catch {
      error = 'Could not save the signature.';
    }
  }
  async function remove(s: Signature) {
    try {
      await library.deleteSignature(s.id);
    } catch {
      error = 'Could not delete the signature.';
    }
  }
  // A signature is untrusted markup like any mail: preview it sandboxed, without scripts.
  const frame = (html: string) =>
    `<!doctype html><meta charset="utf-8"><body style="margin:8px;font:14px system-ui">${html}`;
</script>

<section>
  <h2 class="s-title">Signatures</h2>
  <p class="s-hint">
    Signatures are shared by all your devices. Pick which one an address uses under Addresses.
  </p>
  {#if error}<p class="field-error" role="alert">{error}</p>{/if}

  {#if editing}
    <div class="s-card form">
      <label class="lbl" for="sig-name">Name</label>
      <input id="sig-name" class="input" bind:value={editing.name} />
      <label class="lbl" for="sig-html">HTML</label>
      <textarea
        id="sig-html"
        class="input src"
        rows="9"
        spellcheck="false"
        bind:value={editing.html}
        placeholder="Paste or write the signature as HTML. Inline styles and tables work in every mail app."
      ></textarea>
      {#if editing.html.trim()}
        <iframe title="Signature preview" sandbox="" srcdoc={frame(editing.html)}></iframe>
      {/if}
      <div class="actions">
        <Button variant="ghost" onclick={() => (editing = null)}>Cancel</Button>
        <Button variant="primary" onclick={save}>Save</Button>
      </div>
    </div>
  {:else}
    <ul class="s-card">
      {#each library.signatures as s (s.id)}
        <li class="s-row">
          <span class="grow">{s.name}</span>
          <Button size="sm" variant="ghost" onclick={() => (editing = { ...s })}>Edit</Button>
          <Button size="sm" variant="danger" onclick={() => remove(s)}>Delete</Button>
        </li>
      {:else}
        <li class="s-row"><span class="empty">No signatures yet.</span></li>
      {/each}
    </ul>
    <div class="actions">
      <Button variant="primary" onclick={() => (editing = blank())}>New signature</Button>
    </div>

    <h3 class="sub">Placement</h3>
    <ul class="s-card">
      <li class="s-row">
        <label class="grow" for="sig-above">Above the quoted text in replies</label>
        <input
          id="sig-above"
          type="checkbox"
          checked={settings.value.signatureAbove}
          onchange={(e) => settings.set('signatureAbove', e.currentTarget.checked)}
        />
      </li>
      <li class="s-row">
        <label class="grow" for="sig-delim">Put "-- " before it in the plain-text version</label>
        <input
          id="sig-delim"
          type="checkbox"
          checked={settings.value.signatureDelimiter}
          onchange={(e) => settings.set('signatureDelimiter', e.currentTarget.checked)}
        />
      </li>
    </ul>
  {/if}
</section>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4);
  }
  .src {
    height: auto;
    min-height: 180px;
    padding: var(--space-2) var(--space-3);
    font-family: var(--font-mono);
    font-size: 12px;
    resize: vertical;
  }
  iframe {
    width: 100%;
    height: 160px;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: #fff;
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
  .sub {
    margin: var(--space-6) 0 var(--space-2);
    font-size: 14px;
  }
</style>
