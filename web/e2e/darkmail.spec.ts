import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

// Node's fs, loaded by a computed name so the web tsconfig does not need @types/node.
const { readFileSync } = (await import('node:' + 'fs')) as {
  readFileSync(path: string, encoding: 'utf8'): string;
};

const fixtures: [string, 'simple' | 'designed' | 'dark'][] = [
  ['simple-reply', 'simple'],
  ['receipt-simple-table', 'simple'],
  ['newsletter-designed', 'designed'],
  ['gradient-banner', 'designed'],
  ['already-dark', 'dark'],
];

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

for (const [name, kind] of fixtures) {
  test(`smart dark mode: ${name} is ${kind}`, async ({ page, context }) => {
    const html = readFileSync(`fixtures/dark-mail/${name}.html`, 'utf8');
    await installMock(
      context,
      new MockServer({
        threads: 3,
        bodies: {
          'm-t00000': {
            message_id: 'x',
            html,
            text: null,
            attachments: [],
            unsubscribe: null,
            invite: null,
          },
        },
      }),
    );
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.setViewportSize({ width: 1100, height: 700 });
    await page.goto('/mail/all_inboxes/t00000');
    const iframe = page.locator('iframe[title="Message content"]');
    await expect(iframe).toBeVisible();
    const paint = () =>
      iframe.evaluate((el: HTMLIFrameElement) => {
        const body = el.contentDocument?.body;
        if (!body) return null;
        return { text: getComputedStyle(body).color, bg: getComputedStyle(el).backgroundColor };
      });
    // The frame is visible before its document is parsed; wait for the body instead of racing it.
    await expect.poll(paint).not.toBeNull();
    await page.waitForTimeout(400);
    await page.screenshot({ path: `test-results/dark-mail/${name}.png` });
    const p = (await paint())!;
    const original = page.getByRole('button', { name: 'View original' });
    if (kind === 'simple') {
      // Recoloured onto the app panel: no white card, light text.
      expect(p.bg).not.toBe('rgb(255, 255, 255)');
      await expect(original).toBeVisible();
      await original.click();
      await expect(page.getByRole('button', { name: 'Dark view' })).toBeVisible();
      await expect.poll(async () => (await paint())?.bg).toBe('rgb(255, 255, 255)');
      await page.screenshot({ path: `test-results/dark-mail/${name}-original.png` });
    } else {
      await expect(original).toHaveCount(0);
      if (kind === 'designed') expect(p.bg).toBe('rgb(255, 255, 255)');
    }
  });
}

test('mail with its own dark theme fits a phone and keeps its titles readable', async ({
  page,
  context,
}) => {
  const html = readFileSync('fixtures/dark-mail/own-dark-fixed-width.html', 'utf8');
  await installMock(
    context,
    new MockServer({
      threads: 3,
      bodies: {
        'm-t00000': {
          message_id: 'x',
          html,
          text: null,
          attachments: [],
          unsubscribe: null,
          invite: null,
        },
      },
    }),
  );
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('/mail/all_inboxes/t00000');
  const iframe = page.locator('iframe[title="Message content"]');
  await expect(iframe).toBeVisible();
  await expect
    .poll(() =>
      iframe.evaluate((el: HTMLIFrameElement) => {
        const root = el.contentDocument?.documentElement;
        return root ? root.scrollWidth <= el.clientWidth + 1 : null;
      }),
    )
    .toBe(true);
  const title = await iframe.evaluate((el: HTMLIFrameElement) => {
    const a = el.contentDocument?.querySelector('a.title');
    return a ? getComputedStyle(a).color : null;
  });
  // The title was #252a35 on a dark card: it must now be light.
  const [r, g, b] = title!.match(/\d+/g)!.map(Number) as [number, number, number];
  expect((r + g + b) / 3).toBeGreaterThan(140);
  await page.screenshot({ path: 'test-results/dark-mail/own-dark-fixed-width.png' });
});
