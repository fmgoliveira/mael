/**
 * Light-theme design tokens for places that must not follow the app theme: the mail reader iframe
 * (mail HTML assumes a white page) and the HTML we send (recipients never see our dark theme).
 * `lightTokens.test.ts` checks every value against `design/tokens.json`, so this cannot drift.
 */
export const LIGHT = {
  bg: '#FFFFFF',
  bgInset: '#F3F3F1',
  accentSoft: '#EDEFF9',
  accentInk: '#3E4FA8',
  ink: '#1F1F1D',
  inkMuted: '#6B6A66',
  lineStrong: '#D6D6D3',
  findMatch: '#FCE38A',
  findCurrent: '#F7B955',
} as const;

/** Token name for each `LIGHT` key (for the drift test). */
export const LIGHT_TOKEN_NAMES: Record<keyof typeof LIGHT, string> = {
  bg: 'bg',
  bgInset: 'bg-inset',
  accentSoft: 'accent-soft',
  accentInk: 'accent-ink',
  ink: 'ink',
  inkMuted: 'ink-muted',
  lineStrong: 'line-strong',
  findMatch: 'find-match',
  findCurrent: 'find-current',
};

/** Text colours offered in the composer: the label inks, the only text colours that pass contrast on white. */
export const TEXT_COLORS: { name: string; token: string; value: string }[] = [
  { name: 'Default', token: 'ink', value: '#1F1F1D' },
  { name: 'Gray', token: 'label-gray-ink', value: '#5A5955' },
  { name: 'Brown', token: 'label-brown-ink', value: '#7A4E2E' },
  { name: 'Orange', token: 'label-orange-ink', value: '#A44B12' },
  { name: 'Yellow', token: 'label-yellow-ink', value: '#866100' },
  { name: 'Green', token: 'label-green-ink', value: '#2C6B45' },
  { name: 'Blue', token: 'label-blue-ink', value: '#2350B8' },
  { name: 'Purple', token: 'label-purple-ink', value: '#6B3FA8' },
  { name: 'Pink', token: 'label-pink-ink', value: '#A3346E' },
  { name: 'Red', token: 'label-red-ink', value: '#B0322A' },
];
