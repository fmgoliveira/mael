<script lang="ts">
  import { auth } from './lib/auth/auth.svelte';
  import { router } from './lib/router.svelte';
  import Login from './routes/login/Login.svelte';

  // Guard: signed-out users only see /login; signed-in users never do.
  $effect(() => {
    if (!auth.signedIn && router.route.name !== 'login') router.go({ name: 'login' }, true);
    else if (auth.signedIn && router.route.name === 'login')
      router.go({ name: 'mail', view: 'all_inboxes', threadId: null }, true);
  });
</script>

{#if !auth.signedIn || router.route.name === 'login'}
  <Login onsuccess={() => router.go({ name: 'mail', view: 'all_inboxes', threadId: null }, true)} />
{:else}
  <main class="boot">
    <h1 class="t-display">Mael</h1>
    <p class="t-body">Route: {router.route.name}</p>
    <button onclick={() => auth.logout()}>Sign out</button>
  </main>
{/if}

<style>
  .boot {
    display: grid;
    place-content: center;
    height: 100%;
    gap: var(--space-2);
    text-align: center;
  }
  p,
  h1 {
    margin: 0;
  }
  p {
    color: var(--ink-muted);
  }
</style>
