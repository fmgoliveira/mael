import { describe, expect, it } from 'vitest';
import tokensJson from '../../../../design/tokens.json';
import { LIGHT, LIGHT_TOKEN_NAMES, TEXT_COLORS } from './lightTokens';

const tokens = tokensJson as unknown as {
  color: { tokens: { name: string; value: { light: string } }[] };
};
const light = (name: string) =>
  tokens.color.tokens.find((t) => t.name === name)?.value.light.toUpperCase();

describe('light tokens', () => {
  it('match design/tokens.json', () => {
    for (const [key, value] of Object.entries(LIGHT)) {
      expect(value.toUpperCase(), key).toBe(light(LIGHT_TOKEN_NAMES[key as keyof typeof LIGHT]));
    }
    for (const c of TEXT_COLORS) expect(c.value.toUpperCase(), c.token).toBe(light(c.token));
  });
});
