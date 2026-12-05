<script lang="ts">
  import { LOGO_ASPECT, LOGO_TEXT_PATH, LOGO_VIEWBOX } from '../brand';

  /** Height of the logo in px. */
  let { height = 24 }: { height?: number } = $props();
</script>

<!-- The Mael logo: three bars are the "m" (see design/brand/build.py), the gold dot is the unread marker. -->
<svg
  role="img"
  aria-label="Mael"
  viewBox={LOGO_VIEWBOX}
  width={height * LOGO_ASPECT}
  {height}
  class="brand"
>
  <rect x="0" y="0" width="6.5" height="30" rx="3.25" fill-opacity=".6" />
  <rect x="12" y="0" width="6.5" height="26" rx="3.25" fill-opacity=".8" />
  <rect x="24" y="0" width="6.5" height="34" rx="3.25" />
  <circle cx="37.6" cy="-1.5" r="4.2" class="dot" />
  <path d={LOGO_TEXT_PATH} />
</svg>

<style>
  .brand {
    display: block;
    fill: currentColor;
    color: var(--ink);
  }
  .dot {
    fill: var(--brand-gold);
  }
</style>
