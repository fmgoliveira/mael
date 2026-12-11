<script lang="ts">
  let {
    text,
    hue = 'gray',
    tone,
  }: { text: string; hue?: string; tone?: 'snooze' | 'done' | 'accent' | 'danger' } = $props();
</script>

<span
  class="chip"
  style:background={tone ? `var(--${tone}-soft)` : `var(--label-${hue}-bg)`}
  style:color={tone
    ? `var(--${tone === 'accent' ? 'accent-ink' : tone})`
    : `var(--label-${hue}-ink)`}
>
  {text}
</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    font-size: 12px;
    line-height: 16px;
    font-weight: 500;
    white-space: nowrap;
    flex: none;
  }
</style>
