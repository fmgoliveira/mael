import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

/** Serious and critical axe violations of the page as it is now, as readable lines. */
async function violations(page: Page): Promise<string[]> {
  const r = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  return r.violations
    .filter((v) => v.impact === 'serious' || v.impact === 'critical')
    .map(
      (v) =>
        `${v.id} (${v.impact}): ${v.nodes.length} node(s), e.g. ${v.nodes[0]?.target.join(' ')}`,
    );
}

const screens: [string, string][] = [
  ['inbox', '/mail/all_inboxes'],
  ['conversation', '/mail/all_inboxes/t00001'],
  ['settings appearance', '/settings/appearance'],
  ['settings accounts', '/settings/accounts'],
];

for (const scheme of ['light', 'dark'] as const) {
  for (const [name, url] of screens) {
    test(`axe: ${name} (${scheme}) has no serious or critical violations`, async ({
      page,
      context,
    }) => {
      await installMock(context, new MockServer({ threads: 12 }));
      await page.emulateMedia({ colorScheme: scheme });
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto(url);
      await page.waitForTimeout(700);
      expect(await violations(page)).toEqual([]);
    });
  }
}

test('axe: composer, command palette and the shortcut sheet', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 12 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  await expect(page.getByRole('region', { name: 'Compose message' })).toBeVisible();
  await page.waitForTimeout(500);
  expect(await violations(page)).toEqual([]);
  await page.getByRole('button', { name: 'Save and close' }).click();
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(300);
  expect(await violations(page)).toEqual([]);
});
