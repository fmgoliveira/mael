import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

test('changing an account colour updates the list dots at once', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 8, opsDelay: 400 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/settings/accounts');
  const first = server.accounts[0]!;
  await expect(page.getByRole('heading', { name: 'Accounts' })).toBeVisible();
  const dot = page.locator('li', { hasText: first.email }).locator('.dot');
  const swatch = first.color === 4 ? 5 : 4;
  await page
    .getByRole('radiogroup', { name: `Colour of ${first.email}` })
    .getByRole('radio', { name: `Colour ${swatch}` })
    .click();
  await expect(dot).toHaveCSS(
    'background-color',
    await page.evaluate((c) => {
      const el = document.createElement('i');
      el.style.background = `var(--account-${c})`;
      document.body.append(el);
      const v = getComputedStyle(el).backgroundColor;
      el.remove();
      return v;
    }, swatch),
  );
  await expect.poll(() => server.accounts[0]!.color).toBe(swatch);
});

test('appearance choices apply immediately and survive a reload', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/settings/appearance');
  await page.getByRole('radio', { name: /Dark/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.getByRole('radio', { name: /Comfortable/ }).click();
  await page.getByRole('radio', { name: 'Gmail' }).click();
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('radio', { name: /Comfortable/ })).toHaveAttribute(
    'aria-checked',
    'true',
  );
  await expect(page.getByRole('radio', { name: 'Gmail' })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('button', { name: 'Back to mail' }).click();
  await expect(page).toHaveURL(/\/mail\/all_inboxes/);
});

test('settings tabs stay on one row at phone width', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 4 }));
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('/settings/appearance');
  const tabs = page.getByRole('navigation', { name: 'Settings' }).getByRole('button');
  await expect(tabs).toHaveCount(11);
  const tops = await tabs.evaluateAll((els) =>
    els.map((e) => Math.round(e.getBoundingClientRect().top)),
  );
  expect(new Set(tops).size).toBe(1);
});

test('Esc leaves settings, but not while a field is being edited', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 4 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/settings/accounts');
  await expect(page.getByRole('heading', { name: 'Accounts' })).toBeVisible();
  await page
    .getByLabel(/^Label of /)
    .first()
    .focus();
  await page.keyboard.press('Escape');
  await expect(page).toHaveURL(/settings/);
  await page.getByRole('button', { name: 'Appearance' }).focus();
  await page.keyboard.press('Escape');
  await expect(page).toHaveURL(/\/mail\//);
});

test('server health page shows a problem and the dot beside Settings follows it', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 4 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  const dot = page.getByRole('img', { name: 'Server needs attention' });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByRole('button', { name: /^Settings/ })).toBeVisible();
  await expect(dot).toHaveCount(0);

  server.status = {
    ...server.status,
    attention: {
      level: 'error',
      reasons: [
        { code: 'auth_error', message: 'Personal needs to be reconnected.', account_id: 'a1' },
      ],
    },
    accounts: [
      {
        ...server.status.accounts[0]!,
        status: 'auth_error',
        status_detail: 'Sign-in rejected',
        quota_events_24h: 2,
      },
    ],
  };
  // The sidebar polls; a reload stands in for the wait.
  await page.reload();
  await expect(dot).toBeVisible();
  await page.goto('/settings/health');
  await expect(page.getByRole('heading', { name: 'Server health' })).toBeVisible();
  await expect(page.getByText('Something needs your attention')).toBeVisible();
  await expect(page.getByText('Throttled 2 times in the last 24 h')).toBeVisible();
  await page.getByRole('button', { name: 'Details for Personal' }).click();
  await expect(page.getByText('Sign-in rejected')).toBeVisible();
  await page.screenshot({ path: 'test-results/health-page.png' });
});
