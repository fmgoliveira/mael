<script lang="ts">
  import { auth } from './lib/auth/auth.svelte';
  import { router } from './lib/router.svelte';
  import { mail } from './lib/sync/mail.svelte';
  import Login from './routes/login/Login.svelte';
  import MailRoute from './routes/mail/MailRoute.svelte';
  import Picker from './lib/components/Picker.svelte';
  import { ui } from './lib/ui.svelte';
  import { installKeys } from './lib/keys/engine';
  import Toast from './lib/components/Toast.svelte';
  import Tooltips from './lib/components/Tooltips.svelte';
  import TitleBar from './lib/components/TitleBar.svelte';
  import UpdateBanner from './lib/components/UpdateBanner.svelte';
  import { isDesktop } from './lib/platform';
  import ShellMenu from './lib/components/ShellMenu.svelte';
  import { desktop } from './lib/platform/desktop.svelte';

  // Guard: signed-out users only see /login; signed-in users never do.
  $effect(() => {
    if (!auth.signedIn && router.route.name !== 'login') router.go({ name: 'login' }, true);
    else if (auth.signedIn && router.route.name === 'login')
      router.go({ name: 'mail', view: 'all_inboxes', threadId: null }, true);
  });

  // Mail state lives while signed in; sign-out wipes the local cache.
  $effect(() => {
    if (auth.signedIn) void mail.start();
    else void mail.stop();
  });

  // Shortcuts exist only while signed in.
  $effect(() => {
    if (auth.signedIn) return installKeys();
  });

  // Windows app: links that arrived before sign-in or start-up wait for mail state.
  $effect(() => {
    if (mail.ready) desktop.flushLinks();
  });
  // Windows app: the tray badge follows the unread count.
  $effect(() => {
    if (mail.ready) desktop.setUnread(mail.unread('all_inboxes'));
  });

  const route = $derived(router.route);
</script>

{#if desktop.popout && auth.signedIn}
  {#await import('./lib/components/PopOut.svelte') then { default: PopOut }}
    <PopOut />
  {/await}
{:else if !auth.signedIn || route.name === 'login'}
  <Login onsuccess={() => router.go({ name: 'mail', view: 'all_inboxes', threadId: null }, true)} />
{:else if route.name === 'mail'}
  <MailRoute view={route.view} threadId={route.threadId} />
{:else}
  {#await import('./routes/settings/Settings.svelte') then { default: Settings }}
    <Settings section={route.section} />
  {/await}
{/if}

{#if auth.signedIn}
  <Picker />
  {#if ui.snoozing}
    {#await import('./lib/components/SnoozePicker.svelte') then { default: SnoozePicker }}
      <SnoozePicker />
    {/await}
  {/if}
  {#if ui.paletteOpen}
    {#await import('./lib/components/CommandPalette.svelte') then { default: CommandPalette }}
      <CommandPalette />
    {/await}
  {/if}
  {#if ui.cheatSheetOpen}
    {#await import('./lib/components/CheatSheet.svelte') then { default: CheatSheet }}
      <CheatSheet />
    {/await}
  {/if}
  {#if ui.composeLoaded}
    {#await import('./lib/components/ComposeDock.svelte') then { default: ComposeDock }}
      <ComposeDock />
    {/await}
  {/if}
{/if}
{#if isDesktop()}<TitleBar />{/if}
<ShellMenu />
{#if isDesktop() && !desktop.popout}<UpdateBanner />{/if}
<Toast />
<Tooltips />
