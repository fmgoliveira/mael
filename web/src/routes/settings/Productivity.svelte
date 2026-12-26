<script lang="ts">
  import Button from '../../lib/components/Button.svelte';
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import {
    settings,
    BLOCK_ACTION,
    UNDO_SECONDS,
    bundleSettingKey,
    gatekeeperKey,
  } from '../../lib/settings.svelte';
  import { router } from '../../lib/router.svelte';
  import { BUNDLES, BUNDLE_TITLES } from '../../lib/store/smart';
  import { mail } from '../../lib/sync/mail.svelte';

  const windows = [0, 5, 10, 20, 30].map((s) => ({
    value: String(s),
    label: s === 0 ? 'Off' : `${s} seconds`,
  }));

  const checks = [
    {
      key: 'presendAttachment',
      name: 'Forgotten attachment',
      sub: 'The text says “attached” or “anexo”, but no file is attached.',
    },
    {
      key: 'presendAccount',
      name: 'Wrong account',
      sub: 'Replying from an address the mail was not sent to, or writing from an address the person has not heard from.',
    },
    {
      key: 'presendRecipient',
      name: 'Unusual recipient',
      sub: 'A new address that looks like a typo, an outsider added to a reply, or a reply to more than ten people.',
    },
  ] as const;
</script>

<section>
  <h2 class="s-title">Sending and screening</h2>
  <p class="s-hint">
    These are kept on your Mael server, so they apply to every device and to mail that arrives while
    no window is open.
  </p>

  <h3 class="s-label">Sending</h3>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">Undo send</div>
        <div class="sub">
          Messages wait this long before they leave, so you can take them back. Scheduled messages
          wait for their time.
        </div>
      </div>
      <Dropdown
        label="Undo send window"
        value={String(settings.undoSeconds)}
        options={windows}
        onchange={(v) => settings.setPref(UNDO_SECONDS, Number(v))}
      />
    </div>
  </div>

  <h3 class="s-label">Before sending</h3>
  <p class="s-hint">
    Mael asks you to double-check these. You can always send anyway, and a check that cannot run
    never holds a message back.
  </p>
  <div class="s-card">
    {#each checks as c (c.key)}
      <div class="s-row">
        <label class="grow" for="ps-{c.key}">
          <div class="name">{c.name}</div>
          <div class="sub">{c.sub}</div>
        </label>
        <input
          id="ps-{c.key}"
          type="checkbox"
          checked={settings.value[c.key]}
          onchange={(e) => settings.set(c.key, e.currentTarget.checked)}
        />
      </div>
    {/each}
  </div>

  <h3 class="s-label">Gatekeeper</h3>
  <p class="s-hint">
    With the Gatekeeper on, mail from someone who has never written to you waits in
    <strong>New senders</strong> until you allow it. People you have written to, your contacts and older
    mail are never held.
  </p>
  <div class="s-card">
    {#each mail.accounts as a (a.id)}
      <div class="s-row">
        <label class="grow" for="gk-{a.id}">
          <div class="name">{a.name}</div>
          <div class="sub">{a.email}</div>
        </label>
        <input
          id="gk-{a.id}"
          type="checkbox"
          checked={settings.gatekeeperOn(a.id)}
          onchange={(e) => settings.setPref(gatekeeperKey(a.id), e.currentTarget.checked)}
        />
      </div>
    {:else}
      <div class="s-row"><div class="grow sub">Add an account first.</div></div>
    {/each}
  </div>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">Blocked senders go to</div>
        <div class="sub">Past and future mail from a blocked sender is moved there.</div>
      </div>
      <Dropdown
        label="Where blocked mail goes"
        value={settings.blockAction}
        options={[
          { value: 'spam', label: 'Spam' },
          { value: 'trash', label: 'Trash' },
        ]}
        onchange={(v) => settings.setPref(BLOCK_ACTION, v)}
      />
    </div>
  </div>

  <h3 class="s-label">Newsletter cleanup</h3>
  <p class="s-hint">
    See which mailing lists send you the most and which you never open, then unsubscribe and move
    their mail to Trash in one go.
  </p>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">Newsletter cleanup</div>
        <div class="sub">Volume and open rate per sender, bulk unsubscribe and Trash</div>
      </div>
      <Button size="sm" onclick={() => router.go({ name: 'settings', section: 'cleanup' })}>
        Open
      </Button>
    </div>
  </div>

  <h3 class="s-label">Bundles</h3>
  <p class="s-hint">
    Two or more automated conversations of the same kind in the Notifications category collapse into
    one row. Done all clears a bundle in one tap, and Undo brings it back. Nothing changes at your
    mail provider.
  </p>
  <div class="s-card">
    {#each BUNDLES as b (b)}
      <div class="s-row">
        <label class="grow" for="bundle-{b}">
          <div class="name">{BUNDLE_TITLES[b]}</div>
          <div class="sub">
            {b === 'receipts'
              ? 'Receipts, invoices and payment confirmations'
              : b === 'deliveries'
                ? 'Shipping and delivery updates'
                : 'GitHub, GitLab, CI and package registries'}
          </div>
        </label>
        <input
          id="bundle-{b}"
          type="checkbox"
          checked={settings.bundleOn(b)}
          onchange={(e) => settings.setPref(bundleSettingKey(b), e.currentTarget.checked)}
        />
      </div>
    {/each}
  </div>
</section>
