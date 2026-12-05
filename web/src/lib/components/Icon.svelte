<script lang="ts">
  import { icons, type IconName } from './icons';

  let { name, size = 16, label }: { name: IconName; size?: number; label?: string } = $props();

  type Shape = { tag: 'path' | 'circle' | 'rect'; attrs: Record<string, string> };
  const cache: Partial<Record<IconName, Shape[]>> = {};

  /** Turns the static markup of `icons.ts` into elements, so no HTML injection is needed. */
  function shapes(n: IconName): Shape[] {
    let out = cache[n];
    if (!out) {
      out = [...icons[n].matchAll(/<(path|circle|rect)\s+([^>]*?)\/>/g)].map((m) => ({
        tag: m[1] as Shape['tag'],
        attrs: Object.fromEntries(
          [...m[2]!.matchAll(/([\w-]+)="([^"]*)"/g)].map((a) => [a[1]!, a[2]!]),
        ),
      }));
      cache[n] = out;
    }
    return out;
  }
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : true}
  class="icon"
>
  {#each shapes(name) as s, i (i)}
    <svelte:element this={s.tag} {...s.attrs} />
  {/each}
</svg>

<style>
  .icon {
    flex: none;
    display: block;
  }
</style>
