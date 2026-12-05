<script lang="ts">
  import { router } from './lib/router.svelte';
</script>

<main class="boot">
  <h1 class="t-display">Mael</h1>
  <p class="t-body">Route: {router.route.name}</p>
</main>

<style>
  .boot {
    display: grid;
    place-content: center;
    height: 100%;
    gap: var(--space-2);
    text-align: center;
  }
  p {
    color: var(--ink-muted);
    margin: 0;
  }
  h1 {
    margin: 0;
  }
</style>
