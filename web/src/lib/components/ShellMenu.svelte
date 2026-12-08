<script lang="ts">
  import { shellMenu } from '../platform/shellmenu.svelte';
  import ContextMenu from './ContextMenu.svelte';
</script>

{#if shellMenu.state}
  <ContextMenu
    x={shellMenu.state.x}
    y={shellMenu.state.y}
    items={shellMenu.state.items}
    onclose={() => shellMenu.close()}
  />
{/if}
