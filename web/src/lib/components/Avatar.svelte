<script lang="ts">
  import type { Address } from '../proto/Address';
  import { hueFor, initials } from '../format';
  import { avatarUrl } from '../mail/avatars';

  let {
    address,
    size = 32,
    accountColor,
  }: { address?: Address; size?: number; accountColor?: number } = $props();
  const hue = $derived(hueFor(address?.email ?? ''));

  /** The provider's picture, when there is one; the initials show until it arrives. */
  let photo = $state<string | null>(null);
  $effect(() => {
    const email = address?.email;
    photo = null;
    if (!email) return;
    let stale = false;
    void avatarUrl(email).then((u) => {
      if (!stale) photo = u;
    });
    return () => (stale = true);
  });
</script>

<span
  class="avatar"
  style:width="{size}px"
  style:height="{size}px"
  style:background="var(--label-{hue}-bg)"
  style:color="var(--label-{hue}-ink)"
  style:font-size="{Math.round(size * 0.38)}px"
  aria-hidden="true"
>
  {#if photo}<img src={photo} alt="" draggable="false" />{:else}{initials(address)}{/if}
  {#if accountColor}
    <i style:background="var(--account-{accountColor})"></i>
  {/if}
</span>

<style>
  .avatar {
    position: relative;
    display: inline-grid;
    place-items: center;
    flex: none;
    border-radius: var(--radius-pill);
    font-weight: 600;
    letter-spacing: 0.01em;
    user-select: none;
  }
  img {
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
  }
  /* 10px with its 1.5px ring in the background colour, 2px past the corner (same as the unread dot). */
  i {
    position: absolute;
    right: -0.5px;
    bottom: -0.5px;
    width: 7px;
    height: 7px;
    border-radius: var(--radius-pill);
    box-shadow: 0 0 0 1.5px var(--bg);
  }
</style>
