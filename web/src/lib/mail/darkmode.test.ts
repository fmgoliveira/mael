import { describe, expect, it } from 'vitest';
import {
  classifyMail,
  darkenDocument,
  luminanceOf,
  parseColor,
  remapColor,
  remapStyle,
} from './darkmode';
import { LIGHT_READER, renderHtml } from './render';

const files = import.meta.glob('../../../fixtures/dark-mail/*.html', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const fixture = (name: string) => files[`../../../fixtures/dark-mail/${name}`]!;
const parse = (html: string) => new DOMParser().parseFromString(html, 'text/html');
const lum = (hex: string) => luminanceOf(parseColor(hex)!.rgb);
const hue = (hex: string) => {
  const [r, g, b] = parseColor(hex)!.rgb.map((v) => v / 255) as [number, number, number];
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  if (!d) return 0;
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return h * 60;
};

describe('parseColor', () => {
  it('reads the formats mail uses', () => {
    expect(parseColor('#fff')?.rgb).toEqual([255, 255, 255]);
    expect(parseColor('#1155CC')?.rgb).toEqual([17, 85, 204]);
    expect(parseColor('rgb(10, 20, 30)')?.rgb).toEqual([10, 20, 30]);
    expect(parseColor('rgba(10,20,30,.5)')?.alpha).toBe(0.5);
    expect(parseColor('hsl(0, 100%, 50%)')?.rgb).toEqual([255, 0, 0]);
    expect(parseColor('navy')?.rgb).toEqual([0, 0, 128]);
  });
  it('refuses what is not a colour', () => {
    expect(parseColor('transparent')).toBeNull();
    expect(parseColor('inherit')).toBeNull();
    expect(parseColor('#12')).toBeNull();
    expect(parseColor('url(x)')).toBeNull();
  });
});

describe('remapColor', () => {
  it('turns dark text light and light backgrounds dark', () => {
    expect(lum(remapColor('#222222', 'text'))).toBeGreaterThan(0.35);
    expect(lum(remapColor('#ffffff', 'background'))).toBeLessThan(0.05);
    expect(lum(remapColor('#f5f5f5', 'background'))).toBeLessThan(0.05);
  });
  it('keeps the hue of coloured text', () => {
    const out = remapColor('#1155cc', 'text');
    expect(Math.abs(hue(out) - hue('#1155cc'))).toBeLessThan(6);
    expect(lum(out)).toBeGreaterThan(0.2);
  });
  it('reaches 4.5:1 against the dark app background for any text colour', () => {
    const bg = lum('#1c1c1b');
    for (const c of ['#000000', '#222222', '#b00020', '#1155cc', '#006400', '#800080', '#666666']) {
      const l = lum(remapColor(c, 'text'));
      expect((l + 0.05) / (bg + 0.05)).toBeGreaterThanOrEqual(4.5);
    }
  });
  it('leaves transparent and unknown values alone', () => {
    expect(remapColor('transparent', 'text')).toBe('transparent');
    expect(remapColor('currentcolor', 'text')).toBe('currentcolor');
  });
  it('keeps alpha', () => {
    expect(remapColor('rgba(255,255,255,0.5)', 'background')).toMatch(/^#[0-9a-f]{6}80$/);
  });
});

describe('remapStyle', () => {
  it('rewrites colour declarations only', () => {
    const out = remapStyle('color:#222;font-size:14px;background:#fff;border-left:3px solid #ccc');
    expect(out).toContain('font-size:14px');
    expect(out).not.toMatch(/#222\b|#fff\b|#ccc\b/);
    expect(out).toContain('3px solid');
  });
  it('leaves gradients and images alone', () => {
    const s = 'background:linear-gradient(#fff,#000)';
    expect(remapStyle(s)).toBe(s);
  });
  it('keeps !important', () => {
    expect(remapStyle('color:#000 !important')).toMatch(/color:#[0-9a-f]{6} !important/);
  });
});

describe('classifyMail on the fixture set', () => {
  it.each([
    ['simple-reply.html', 'simple'],
    ['receipt-simple-table.html', 'simple'],
    ['newsletter-designed.html', 'designed'],
    ['gradient-banner.html', 'designed'],
    ['already-dark.html', 'dark'],
  ])('%s is %s', (file, kind) => {
    expect(classifyMail(parse(fixture(file))).kind).toBe(kind);
  });
  it('reports the background of dark mail', () => {
    expect(classifyMail(parse(fixture('already-dark.html'))).background).toBe('#121212');
  });
  it('every fixture file is covered', () => {
    expect(
      Object.keys(files)
        .map((f) => f.split('/').pop())
        .sort(),
    ).toEqual([
      'already-dark.html',
      'gradient-banner.html',
      'newsletter-designed.html',
      'own-dark-fixed-width.html',
      'receipt-simple-table.html',
      'simple-reply.html',
    ]);
  });
});

describe('darkenDocument', () => {
  it('leaves no light colour on a simple message', () => {
    const doc = parse(fixture('receipt-simple-table.html'));
    darkenDocument(doc);
    const html = doc.body.innerHTML;
    expect(html).not.toMatch(/#ffffff|#111111|#f5f5f5|#dddddd|color:#333333/i);
    // The white page colour is dropped so the message sits on the app's panel.
    expect(doc.querySelector('table')?.getAttribute('style')).not.toMatch(/background/);
  });
});

describe('renderHtml in the dark theme', () => {
  const dark = { ...LIGHT_READER, bg: '#1c1c1b', ink: '#eeeeee', dark: true };
  const opts = { allowImages: false, origin: 'https://m.test', theme: dark, smartDark: true };
  it('recolours simple mail onto the app background', () => {
    const r = renderHtml(fixture('simple-reply.html'), opts);
    expect(r.kind).toBe('simple');
    expect(r.transformed).toBe(true);
    expect(r.native).toBe(true);
  });
  it('inverts designed mail with pictures kept as they are', () => {
    const r = renderHtml(fixture('newsletter-designed.html'), opts);
    expect(r.kind).toBe('designed');
    expect(r.transformed).toBe(false);
    expect(r.inverted).toBe(true);
    expect(r.native).toBe(false);
    expect(r.srcdoc).toContain('filter: invert(1) hue-rotate(180deg) contrast(.85)');
  });
  it('draws no paper-white box behind mail, in either theme', () => {
    const html =
      '<table bgcolor="ffffff"><tr><td style="background-color:#ffffff"><div style="background:white">Olá</div></td></tr></table>';
    for (const theme of [dark, LIGHT_READER]) {
      const r = renderHtml(html, { ...opts, theme });
      expect(r.srcdoc).not.toMatch(
        /bgcolor=|background-color:\s*(#fff|white)|background:\s*white/i,
      );
      expect(r.srcdoc).not.toMatch(/html\s*,\s*body\s*{[^}]*background:\s*#(?!0)/);
    }
  });
  it('recolours mail with a picture behind its content instead of inverting or carding it', () => {
    const r = renderHtml('<table><tr><td background="x.png"><p>Hi</p></td></tr></table>', opts);
    expect(r.kind).toBe('designed');
    expect(r.inverted).toBe(false);
    expect(r.transformed).toBe(true);
  });
  it('reads bare-hex bgcolor and extra colour names', () => {
    expect(parseColor('ffffff')?.rgb).toEqual([255, 255, 255]);
    expect(parseColor('ghostwhite')?.rgb).toEqual([248, 248, 255]);
  });
  it('shows already-dark mail on its own background without a card', () => {
    const r = renderHtml(fixture('already-dark.html'), opts);
    expect(r.kind).toBe('dark');
    expect(r.ownBackground).toBe('#121212');
    expect(r.srcdoc).toContain('html { background: #121212; }');
    expect(r.srcdoc).toContain('background: transparent');
  });
  it('"view original" and the setting switch it all off', () => {
    expect(renderHtml(fixture('simple-reply.html'), { ...opts, original: true }).transformed).toBe(
      false,
    );
    expect(
      renderHtml(fixture('simple-reply.html'), { ...opts, smartDark: false }).transformed,
    ).toBe(false);
  });
  it('does nothing in the light theme', () => {
    const r = renderHtml(fixture('simple-reply.html'), {
      allowImages: false,
      origin: 'https://m.test',
    });
    expect(r.transformed).toBe(false);
  });
});

describe('fillDarkGaps (mail with its own dark theme)', () => {
  const doc = () => parse(fixture('own-dark-fixed-width.html'));

  it('lightens dark text and drops paper-white wrappers the dark theme forgot', async () => {
    const { fillDarkGaps } = await import('./darkmode');
    const d = doc();
    fillDarkGaps(d);
    const title = d.querySelector<HTMLElement>('a.title')!;
    expect(luminanceOf(parseColor(title.style.color)!.rgb)).toBeGreaterThan(0.3);
    expect(d.querySelector('table.outer')!.hasAttribute('bgcolor')).toBe(false);
    expect(d.querySelector<HTMLElement>('table.outer')!.style.backgroundColor).toBe('transparent');
    // A light fill that is not paper becomes a dark one, and its dark text becomes light.
    const cell = d.querySelector<HTMLElement>('table[width="240"] td')!;
    expect(luminanceOf(parseColor(cell.style.color)!.rgb)).toBeGreaterThan(0.3);
  });

  it('is applied by renderHtml only when the mail has its own dark theme', () => {
    const dark = { ...LIGHT_READER, dark: true };
    const own = renderHtml(fixture('own-dark-fixed-width.html'), {
      allowImages: false,
      origin: 'https://m.test',
      theme: dark,
    });
    expect(own.native).toBe(true);
    expect(own.srcdoc).not.toContain('color: rgb(37, 42, 53)');
    expect(own.srcdoc).not.toContain('#252a35');
  });
});
